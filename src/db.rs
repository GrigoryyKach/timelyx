//! SQLite storage (WAL mode): sessions, apps, sites, custom categories and limits.
//!
//! The tracker process writes; the window process reads and edits categories. Sessions are appended in batches
//! (once a minute and on exit), never one by one, and a slice that continues the previous row of the same
//! activity extends that row instead of adding a new one.

use chrono::TimeZone;
use rusqlite::{params, Connection, OptionalExtension};
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::cats;
use crate::rules;

#[derive(Clone, Debug, PartialEq)]
pub struct AppRow {
    pub id: i64,
    pub exe: String,
    pub name: String,
    pub category: String,
    /// The user chose the category, so automatic rules (fullscreen means game) leave it alone.
    pub manual: bool,
    pub hidden: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SiteRow {
    pub id: i64,
    pub name: String,
    /// `None`: the site counts in its browser's category.
    pub category: Option<String>,
    pub hidden: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CategoryRow {
    pub id: String,
    pub name: String,
    pub color: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LimitRow {
    /// `category` or `app`.
    pub kind: String,
    /// A category id, or an app id as text.
    pub target: String,
    pub minutes: u32,
}

/// One session with its effective category already resolved (the site's own category wins over the browser's).
#[derive(Clone, Debug, PartialEq)]
pub struct SessionRow {
    pub start: i64,
    pub end: i64,
    pub app_id: i64,
    pub site_id: Option<i64>,
    pub category: String,
}

struct Last {
    id: i64,
    app: i64,
    site: Option<i64>,
    end: i64,
}

pub struct Db {
    conn: Connection,
    last: Option<Last>,
    dir: Option<PathBuf>,
}

/// Copy of the database made before the programs were merged by key (it holds personal data: it is deleted after two weeks).
pub const BACKUP_NAME: &str = "timelyx-before-1.2.db";
const BACKUP_KEEP_SECS: u64 = 14 * 86_400;
const SCHEMA_VERSION: i64 = 2;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS apps(
    id INTEGER PRIMARY KEY,
    exe TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    category TEXT NOT NULL,
    manual INTEGER NOT NULL DEFAULT 0,
    hidden INTEGER NOT NULL DEFAULT 0,
    key TEXT
);
CREATE TABLE IF NOT EXISTS sites(
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    category TEXT,
    hidden INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS sessions(
    id INTEGER PRIMARY KEY,
    start INTEGER NOT NULL,
    end INTEGER NOT NULL,
    app_id INTEGER NOT NULL REFERENCES apps(id),
    site_id INTEGER REFERENCES sites(id)
);
CREATE INDEX IF NOT EXISTS sessions_start ON sessions(start);
CREATE INDEX IF NOT EXISTS sessions_end ON sessions(end);
CREATE INDEX IF NOT EXISTS sessions_app ON sessions(app_id, start);
CREATE INDEX IF NOT EXISTS sessions_site ON sessions(site_id, start);
CREATE TABLE IF NOT EXISTS categories(
    n INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    color INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS limits(
    kind TEXT NOT NULL,
    target TEXT NOT NULL,
    minutes INTEGER NOT NULL,
    PRIMARY KEY(kind, target)
);
CREATE TABLE IF NOT EXISTS meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
";

type R<T> = rusqlite::Result<T>;

impl Db {
    /// Opens (and creates) `timelyx.db` in `dir`.
    pub fn open(dir: &Path) -> R<Db> {
        let _ = std::fs::create_dir_all(dir);
        let mut db = Self::init(Connection::open(dir.join("timelyx.db"))?, Some(dir))?;
        db.dir = Some(dir.to_path_buf());
        remove_old_backup(dir);
        Ok(db)
    }

    #[cfg(test)]
    pub fn open_memory() -> R<Db> {
        Self::init(Connection::open_in_memory()?, None)
    }

    fn init(mut conn: Connection, dir: Option<&Path>) -> R<Db> {
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        // WAL lets the window read while the tracker writes. `journal_mode` answers with a row, so use query_row.
        let _: String = conn.query_row("PRAGMA journal_mode=WAL", [], |r| r.get(0))?;
        conn.execute_batch("PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON;")?;
        conn.execute_batch(SCHEMA)?;
        // Databases of version 1 have no `key` column.
        let has_key: i64 = conn.query_row("SELECT COUNT(*) FROM pragma_table_info('apps') WHERE name='key'", [], |r| r.get(0))?;
        if has_key == 0 {
            let _ = conn.execute_batch("ALTER TABLE apps ADD COLUMN key TEXT;");
        }
        conn.execute_batch("CREATE UNIQUE INDEX IF NOT EXISTS apps_key ON apps(key);")?;
        // A failed migration never stops the program: the data stays as it is and the next start tries again.
        let _ = migrate(&mut conn, dir);
        Ok(Db { conn, last: None, dir: dir.map(Path::to_path_buf) })
    }

    // ───────────── apps and sites ─────────────

    fn app_from(r: &rusqlite::Row) -> R<AppRow> {
        Ok(AppRow { id: r.get(0)?, exe: r.get(1)?, name: r.get(2)?, category: r.get(3)?, manual: r.get::<_, i64>(4)? != 0, hidden: r.get::<_, i64>(5)? != 0 })
    }

    /// The row for a program, found by its key (see `rules::app_key`) and created with `name` and `category` the first
    /// time it is seen. `exe` is the path just seen; the row keeps the latest one.
    pub fn app_for(&self, exe: &str, name: &str, category: &str) -> R<AppRow> {
        let key = rules::app_key(exe);
        const COLS: &str = "SELECT id,exe,name,category,manual,hidden FROM apps";
        if let Some(mut a) = self.conn.query_row(&format!("{COLS} WHERE key=?1"), [&key], Self::app_from).optional()? {
            if a.exe != exe && self.conn.execute("UPDATE apps SET exe=?2 WHERE id=?1", params![a.id, exe]).is_ok() {
                a.exe = exe.to_string();
            }
            return Ok(a);
        }
        // A row from an older version that the migration has not reached yet.
        if let Some(a) = self.conn.query_row(&format!("{COLS} WHERE exe=?1 AND key IS NULL"), [exe], Self::app_from).optional()? {
            self.conn.execute("UPDATE apps SET key=?2 WHERE id=?1 AND key IS NULL", params![a.id, key])?;
            return Ok(a);
        }
        self.conn.execute("INSERT INTO apps(exe,name,category,key) VALUES(?1,?2,?3,?4)", params![exe, name, category, key])?;
        Ok(AppRow { id: self.conn.last_insert_rowid(), exe: exe.into(), name: name.into(), category: category.into(), manual: false, hidden: false })
    }

    pub fn apps(&self) -> R<Vec<AppRow>> {
        let mut st = self.conn.prepare("SELECT id,exe,name,category,manual,hidden FROM apps ORDER BY name COLLATE NOCASE")?;
        let rows = st.query_map([], Self::app_from)?.collect::<R<Vec<_>>>()?;
        Ok(rows)
    }

    /// The user's choice: the automatic rules never change it again.
    pub fn set_app_category(&self, id: i64, category: &str) -> R<()> {
        self.conn.execute("UPDATE apps SET category=?2, manual=1 WHERE id=?1", params![id, category])?;
        Ok(())
    }

    /// An automatic change (fullscreen means a game). Ignored for apps the user has categorised.
    pub fn set_app_auto_category(&self, id: i64, category: &str) -> R<()> {
        self.conn.execute("UPDATE apps SET category=?2 WHERE id=?1 AND manual=0", params![id, category])?;
        Ok(())
    }

    pub fn rename_app(&self, id: i64, name: &str) -> R<()> {
        self.conn.execute("UPDATE apps SET name=?2 WHERE id=?1", params![id, name.trim()])?;
        Ok(())
    }

    pub fn set_app_hidden(&self, id: i64, hidden: bool) -> R<()> {
        self.conn.execute("UPDATE apps SET hidden=?2 WHERE id=?1", params![id, hidden as i64])?;
        Ok(())
    }

    /// The row for a site, created with its shipped default category the first time it is seen.
    pub fn site_for(&self, name: &str, default_category: Option<&str>) -> R<SiteRow> {
        if let Some(s) = self.conn.query_row("SELECT id,name,category,hidden FROM sites WHERE name=?1", [name], Self::site_from).optional()? {
            return Ok(s);
        }
        self.conn.execute("INSERT INTO sites(name,category) VALUES(?1,?2)", params![name, default_category])?;
        Ok(SiteRow { id: self.conn.last_insert_rowid(), name: name.into(), category: default_category.map(str::to_string), hidden: false })
    }

    fn site_from(r: &rusqlite::Row) -> R<SiteRow> {
        Ok(SiteRow { id: r.get(0)?, name: r.get(1)?, category: r.get(2)?, hidden: r.get::<_, i64>(3)? != 0 })
    }

    pub fn sites(&self) -> R<Vec<SiteRow>> {
        let mut st = self.conn.prepare("SELECT id,name,category,hidden FROM sites ORDER BY name COLLATE NOCASE")?;
        let rows = st.query_map([], Self::site_from)?.collect::<R<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn set_site_category(&self, id: i64, category: Option<&str>) -> R<()> {
        self.conn.execute("UPDATE sites SET category=?2 WHERE id=?1", params![id, category])?;
        Ok(())
    }

    pub fn set_site_hidden(&self, id: i64, hidden: bool) -> R<()> {
        self.conn.execute("UPDATE sites SET hidden=?2 WHERE id=?1", params![id, hidden as i64])?;
        Ok(())
    }

    // ───────────── categories ─────────────

    pub fn categories(&self) -> R<Vec<CategoryRow>> {
        let mut st = self.conn.prepare("SELECT n,name,color FROM categories ORDER BY n")?;
        let rows = st
            .query_map([], |r| Ok(CategoryRow { id: format!("c{}", r.get::<_, i64>(0)?), name: r.get(1)?, color: r.get::<_, i64>(2)? as u32 }))?
            .collect::<R<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn add_category(&self, name: &str, color: u32) -> R<String> {
        self.conn.execute("INSERT INTO categories(name,color) VALUES(?1,?2)", params![name.trim(), color as i64])?;
        Ok(format!("c{}", self.conn.last_insert_rowid()))
    }

    pub fn update_category(&self, id: &str, name: &str, color: u32) -> R<()> {
        if let Some(n) = id.strip_prefix('c').and_then(|n| n.parse::<i64>().ok()) {
            self.conn.execute("UPDATE categories SET name=?2,color=?3 WHERE n=?1", params![n, name.trim(), color as i64])?;
        }
        Ok(())
    }

    /// Deletes a custom category. What used it falls back: programs to Other, sites to their browser's category.
    pub fn delete_category(&self, id: &str) -> R<()> {
        let Some(n) = id.strip_prefix('c').and_then(|n| n.parse::<i64>().ok()) else { return Ok(()) };
        self.conn.execute("DELETE FROM categories WHERE n=?1", [n])?;
        self.conn.execute("UPDATE apps SET category=?2 WHERE category=?1", params![id, cats::OTHER])?;
        self.conn.execute("UPDATE sites SET category=NULL WHERE category=?1", [id])?;
        self.conn.execute("DELETE FROM limits WHERE kind='category' AND target=?1", [id])?;
        Ok(())
    }

    // ───────────── limits ─────────────

    pub fn limits(&self) -> R<Vec<LimitRow>> {
        let mut st = self.conn.prepare("SELECT kind,target,minutes FROM limits ORDER BY kind,target")?;
        let rows = st
            .query_map([], |r| Ok(LimitRow { kind: r.get(0)?, target: r.get(1)?, minutes: r.get::<_, i64>(2)? as u32 }))?
            .collect::<R<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn set_limit(&self, kind: &str, target: &str, minutes: u32) -> R<()> {
        self.conn.execute(
            "INSERT INTO limits(kind,target,minutes) VALUES(?1,?2,?3) ON CONFLICT(kind,target) DO UPDATE SET minutes=excluded.minutes",
            params![kind, target, minutes as i64],
        )?;
        Ok(())
    }

    pub fn remove_limit(&self, kind: &str, target: &str) -> R<()> {
        self.conn.execute("DELETE FROM limits WHERE kind=?1 AND target=?2", params![kind, target])?;
        Ok(())
    }

    // ───────────── meta ─────────────

    pub fn meta(&self, key: &str) -> Option<String> {
        self.conn.query_row("SELECT value FROM meta WHERE key=?1", [key], |r| r.get(0)).optional().ok().flatten()
    }

    pub fn set_meta(&self, key: &str, value: &str) -> R<()> {
        self.conn.execute("INSERT INTO meta(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value", params![key, value])?;
        Ok(())
    }

    // ───────────── sessions ─────────────

    /// Appends sessions `(start, end, app_id, site_id)` in one transaction. A slice that starts where the previous
    /// row of the same app and site ended (within a second) extends that row.
    pub fn append_sessions(&mut self, list: &[(i64, i64, i64, Option<i64>)]) -> R<()> {
        if list.is_empty() {
            return Ok(());
        }
        let tx = self.conn.transaction()?;
        let mut last = self.last.take();
        for &(start, end, app, site) in list {
            if end <= start {
                continue;
            }
            match &mut last {
                // Never merge across local midnight: a row stays inside one day.
                Some(l) if l.app == app && l.site == site && (start - l.end).abs() <= 1 && crate::engine::day_start(&chrono::Local, start) != start => {
                    tx.execute("UPDATE sessions SET end=?2 WHERE id=?1", params![l.id, end])?;
                    l.end = end;
                }
                _ => {
                    tx.execute("INSERT INTO sessions(start,end,app_id,site_id) VALUES(?1,?2,?3,?4)", params![start, end, app, site])?;
                    last = Some(Last { id: tx.last_insert_rowid(), app, site, end });
                }
            }
        }
        tx.commit()?;
        self.last = last;
        Ok(())
    }

    /// Forgets the last written row (after rows were deleted by another process).
    pub fn forget_last(&mut self) {
        self.last = None;
    }

    /// Sessions that touch `[from, to)`, with their effective category. Hidden apps and sites are left out.
    pub fn rows(&self, from: i64, to: i64) -> R<Vec<SessionRow>> {
        self.rows_inner(from, to, false)
    }

    /// Like [`Db::rows`], but hidden apps and sites are included (for the list that lets you show them again).
    pub fn rows_with_hidden(&self, from: i64, to: i64) -> R<Vec<SessionRow>> {
        self.rows_inner(from, to, true)
    }

    fn rows_inner(&self, from: i64, to: i64, hidden: bool) -> R<Vec<SessionRow>> {
        let mut st = self.conn.prepare(
            "SELECT s.start, s.end, s.app_id, s.site_id,
                    CASE WHEN s.site_id IS NOT NULL AND st.category IS NOT NULL THEN st.category ELSE a.category END
             FROM sessions s
             JOIN apps a ON a.id = s.app_id
             LEFT JOIN sites st ON st.id = s.site_id
             WHERE s.end > ?1 AND s.start < ?2 AND (?3 = 1 OR (a.hidden = 0 AND COALESCE(st.hidden, 0) = 0))
             ORDER BY s.start",
        )?;
        let rows = st
            .query_map(params![from, to, hidden as i64], |r| Ok(SessionRow { start: r.get(0)?, end: r.get(1)?, app_id: r.get(2)?, site_id: r.get(3)?, category: r.get(4)? }))?
            .collect::<R<Vec<_>>>()?;
        Ok(rows)
    }

    /// Time of the very first session, if any.
    pub fn first_start(&self) -> Option<i64> {
        self.conn.query_row("SELECT MIN(start) FROM sessions", [], |r| r.get::<_, Option<i64>>(0)).ok().flatten()
    }

    /// Deletes sessions that ended before `cutoff`.
    pub fn apply_retention(&mut self, cutoff: i64) -> R<usize> {
        self.last = None;
        Ok(self.conn.execute("DELETE FROM sessions WHERE end < ?1", [cutoff])?)
    }

    /// Deletes every tracked session, program and site (custom categories and limits stay).
    pub fn delete_all(&mut self) -> R<()> {
        self.last = None;
        self.conn.execute_batch("DELETE FROM sessions; DELETE FROM sites; DELETE FROM apps; DELETE FROM meta;")?;
        let _ = self.conn.execute_batch("VACUUM;");
        // The copy made before the migration holds the same personal data.
        if let Some(d) = &self.dir {
            let _ = std::fs::remove_file(d.join(BACKUP_NAME));
            let _ = std::fs::remove_file(d.join(format!("{BACKUP_NAME}.tmp")));
        }
        Ok(())
    }

    #[cfg(test)]
    pub fn session_count(&self) -> i64 {
        self.conn.query_row("SELECT COUNT(*) FROM sessions", [], |r| r.get(0)).unwrap_or(0)
    }

    /// Rows for the CSV export, hidden items included, in time order.
    pub fn export_rows(&self, from: i64, to: i64) -> R<Vec<ExportRow>> {
        let mut st = self.conn.prepare(
            "SELECT s.start, s.end, a.name, st.name,
                    CASE WHEN s.site_id IS NOT NULL AND st.category IS NOT NULL THEN st.category ELSE a.category END
             FROM sessions s
             JOIN apps a ON a.id = s.app_id
             LEFT JOIN sites st ON st.id = s.site_id
             WHERE s.start >= ?1 AND s.start < ?2
             ORDER BY s.start",
        )?;
        let rows = st
            .query_map([from, to], |r| Ok(ExportRow { start: r.get(0)?, end: r.get(1)?, app: r.get(2)?, site: r.get(3)?, category: r.get(4)? }))?
            .collect::<R<Vec<_>>>()?;
        Ok(rows)
    }
}

fn remove_old_backup(dir: &Path) {
    let f = dir.join(BACKUP_NAME);
    let old = std::fs::metadata(&f)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|e| e.as_secs() > BACKUP_KEEP_SECS);
    if old {
        let _ = std::fs::remove_file(f);
    }
}

fn needs_migration(conn: &Connection) -> R<bool> {
    let v: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if v < SCHEMA_VERSION {
        return Ok(true);
    }
    // An older version running next to this one may have added programs without a key.
    Ok(conn.query_row("SELECT EXISTS(SELECT 1 FROM apps WHERE key IS NULL)", [], |r| r.get::<_, i64>(0))? != 0)
}

/// Makes a copy of the database next to it. Returns false when the copy could not be made.
fn backup(conn: &Connection, dir: &Path) -> bool {
    let target = dir.join(BACKUP_NAME);
    if target.exists() {
        return true;
    }
    let tmp = dir.join(format!("{BACKUP_NAME}.tmp"));
    let _ = std::fs::remove_file(&tmp);
    let Some(t) = tmp.to_str() else { return false };
    if conn.execute("VACUUM INTO ?1", [t]).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return false;
    }
    std::fs::rename(&tmp, &target).is_ok()
}

#[derive(Debug)]
struct OldApp {
    id: i64,
    exe: String,
    name: String,
    category: String,
    manual: bool,
    hidden: bool,
    key: String,
    last: i64,
}

/// Version 1 told programs apart by the full path of the executable, so every update of a Store app or a folder
/// change made a new row. This merges the rows that share a key (see `rules::app_key`): all sessions move to one
/// row, so not a second of recorded time changes. Everything runs in one transaction that is rolled back when the
/// number of sessions or the recorded time of any program differs afterwards.
fn migrate(conn: &mut Connection, dir: Option<&Path>) -> R<()> {
    if !needs_migration(conn)? {
        return Ok(());
    }
    let apps: i64 = conn.query_row("SELECT COUNT(*) FROM apps", [], |r| r.get(0))?;
    if apps > 0 {
        if let Some(d) = dir {
            if !backup(conn, d) {
                return Err(rusqlite::Error::InvalidQuery);
            }
        }
    }
    let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    // Another process may have done it while this one waited for the lock.
    if !needs_migration(&tx)? {
        return Ok(());
    }
    let mut list: Vec<OldApp> = {
        let mut st = tx.prepare(
            "SELECT a.id,a.exe,a.name,a.category,a.manual,a.hidden,a.key,COALESCE((SELECT MAX(end) FROM sessions WHERE app_id=a.id),0)
             FROM apps a ORDER BY a.id",
        )?;
        let rows = st
            .query_map([], |r| {
                Ok(OldApp {
                    id: r.get(0)?,
                    exe: r.get(1)?,
                    name: r.get(2)?,
                    category: r.get(3)?,
                    manual: r.get::<_, i64>(4)? != 0,
                    hidden: r.get::<_, i64>(5)? != 0,
                    key: r.get::<_, Option<String>>(6)?.unwrap_or_default(),
                    last: r.get(7)?,
                })
            })?
            .collect::<R<Vec<_>>>()?;
        rows
    };
    for a in &mut list {
        if a.key.is_empty() {
            a.key = rules::app_key(&a.exe);
        }
    }
    let totals = |tx: &Connection| -> R<(i64, i64)> {
        tx.query_row("SELECT COUNT(*), COALESCE(SUM(end-start),0) FROM sessions", [], |r| Ok((r.get(0)?, r.get(1)?)))
    };
    let before = totals(&tx)?;
    // Time per program key before and after.
    let per_app = |tx: &Connection| -> R<Vec<(i64, i64, i64)>> {
        let mut st = tx.prepare("SELECT app_id, COUNT(*), COALESCE(SUM(end-start),0) FROM sessions GROUP BY app_id")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<R<Vec<_>>>()?;
        Ok(rows)
    };
    let old_per_app = per_app(&tx)?;

    let mut keys: Vec<String> = list.iter().map(|a| a.key.clone()).collect();
    keys.sort();
    keys.dedup();
    // Expected (sessions, seconds) per surviving row.
    let mut expected: Vec<(i64, i64, i64)> = Vec::new();
    for key in keys {
        let mut group: Vec<&OldApp> = list.iter().filter(|a| a.key == key).collect();
        // The row with the latest session survives; ties go to the newest row.
        group.sort_by_key(|a| (a.last, a.id));
        let surv = *group.last().unwrap();
        let legacy_custom = |a: &&OldApp| a.name != rules::legacy_name(&a.exe) && a.name != rules::app_name(&a.exe);
        let name = group.iter().rev().find(|a| legacy_custom(a)).map(|a| a.name.clone()).unwrap_or_else(|| rules::app_name(&surv.exe));
        let manual = group.iter().rev().find(|a| a.manual);
        let (category, is_manual) = match manual {
            Some(a) => (a.category.clone(), true),
            None => (
                group.iter().rev().find(|a| a.category != cats::OTHER).map(|a| a.category.clone()).unwrap_or_else(|| surv.category.clone()),
                false,
            ),
        };
        let hidden = group.iter().any(|a| a.hidden);
        let (mut n, mut secs) = (0, 0);
        let mut limit: Option<i64> = None;
        let sid = surv.id;
        for a in &group {
            if let Some((_, c, t)) = old_per_app.iter().find(|(id, _, _)| *id == a.id) {
                n += c;
                secs += t;
            }
            let lim: Option<i64> = tx
                .query_row("SELECT minutes FROM limits WHERE kind='app' AND target=?1", [a.id.to_string()], |r| r.get(0))
                .optional()?;
            if let Some(m) = lim {
                limit = Some(limit.map_or(m, |c| c.min(m)));
            }
            if a.id != sid {
                tx.execute("UPDATE sessions SET app_id=?1 WHERE app_id=?2", params![sid, a.id])?;
                tx.execute("DELETE FROM limits WHERE kind='app' AND target=?1", [a.id.to_string()])?;
                // The "already announced today" marks follow the program too.
                let old_mark = format!("limit:app:{}", a.id);
                let new_mark = format!("limit:app:{sid}");
                let mark: Option<String> = tx.query_row("SELECT value FROM meta WHERE key=?1", [&old_mark], |r| r.get(0)).optional()?;
                if let Some(v) = mark {
                    tx.execute("INSERT INTO meta(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=MAX(value, excluded.value)", params![new_mark, v])?;
                    tx.execute("DELETE FROM meta WHERE key=?1", [&old_mark])?;
                }
                tx.execute("DELETE FROM apps WHERE id=?1", [a.id])?;
            }
        }
        if let Some(m) = limit {
            tx.execute(
                "INSERT INTO limits(kind,target,minutes) VALUES('app',?1,?2) ON CONFLICT(kind,target) DO UPDATE SET minutes=excluded.minutes",
                params![sid.to_string(), m],
            )?;
        }
        // The old `exe` of a deleted row can be taken over by the survivor only after those rows are gone.
        tx.execute(
            "UPDATE apps SET key=?2, name=?3, category=?4, manual=?5, hidden=?6, exe=?7 WHERE id=?1",
            params![sid, key, name, category, is_manual as i64, hidden as i64, surv.exe],
        )?;
        expected.push((sid, n, secs));
    }
    // Nothing may be lost: the same sessions, the same time, in total and for every program.
    let after = totals(&tx)?;
    let mut now_per_app = per_app(&tx)?;
    let mut exp = expected.into_iter().filter(|(_, n, _)| *n > 0).collect::<Vec<_>>();
    now_per_app.sort();
    exp.sort();
    if after != before || now_per_app != exp {
        return Err(rusqlite::Error::StatementChangedRows(0));
    }
    tx.execute_batch(&format!("PRAGMA user_version={SCHEMA_VERSION};"))?;
    tx.commit()
}

#[derive(Clone, Debug, PartialEq)]
pub struct ExportRow {
    pub start: i64,
    pub end: i64,
    pub app: String,
    pub site: Option<String>,
    pub category: String,
}

fn csv_field(s: &str) -> String {
    // A leading =, +, - or @ would be read as a formula by spreadsheets.
    let needs_guard = s.starts_with(['=', '+', '-', '@']);
    let s = if needs_guard { format!("'{s}") } else { s.to_string() };
    if s.contains([',', '"', '\n', '\r', ';']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s
    }
}

/// Writes the sessions as CSV: date, start, end, seconds, app, site, category. `cat_name` turns a category id into
/// its name; `site_label` turns the stored special site names into text.
pub fn write_csv<Tz: TimeZone, W: Write>(
    rows: &[ExportRow],
    tz: &Tz,
    cat_name: &dyn Fn(&str) -> String,
    site_label: &dyn Fn(&str) -> String,
    out: &mut W,
) -> std::io::Result<()>
where
    Tz::Offset: std::fmt::Display,
{
    writeln!(out, "date,start,end,seconds,app,site,category")?;
    for r in rows {
        let (Some(a), Some(b)) = (tz.timestamp_opt(r.start, 0).single(), tz.timestamp_opt(r.end, 0).single()) else { continue };
        writeln!(
            out,
            "{},{},{},{},{},{},{}",
            a.format("%Y-%m-%d"),
            a.format("%H:%M:%S"),
            b.format("%H:%M:%S"),
            r.end - r.start,
            csv_field(&r.app),
            csv_field(&r.site.as_deref().map(site_label).unwrap_or_default()),
            csv_field(&cat_name(&r.category)),
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;

    fn db() -> Db {
        Db::open_memory().unwrap()
    }

    #[test]
    fn apps_and_sites_are_created_once() {
        let d = db();
        let a = d.app_for(r"C:\x\chrome.exe", "Google Chrome", cats::BROWSER).unwrap();
        let b = d.app_for(r"C:\x\chrome.exe", "Other name", cats::OTHER).unwrap();
        assert_eq!(a.id, b.id);
        assert_eq!(b.name, "Google Chrome");
        let s = d.site_for("YouTube", Some(cats::VIDEO)).unwrap();
        assert_eq!(s.category.as_deref(), Some(cats::VIDEO));
        assert_eq!(d.site_for("YouTube", None).unwrap().id, s.id);
        assert_eq!(d.site_for("The Verge", None).unwrap().category, None);
    }

    #[test]
    fn manual_category_beats_automatic() {
        let d = db();
        let a = d.app_for("g.exe", "G", cats::OTHER).unwrap();
        d.set_app_auto_category(a.id, cats::GAMES).unwrap();
        assert_eq!(d.apps().unwrap()[0].category, cats::GAMES);
        d.set_app_category(a.id, cats::OFFICE).unwrap();
        d.set_app_auto_category(a.id, cats::GAMES).unwrap();
        let row = &d.apps().unwrap()[0];
        assert_eq!(row.category, cats::OFFICE);
        assert!(row.manual);
    }

    #[test]
    fn slices_of_one_activity_extend_one_row() {
        let mut d = db();
        let a = d.app_for("a.exe", "A", cats::CODE).unwrap();
        let b = d.app_for("b.exe", "B", cats::CODE).unwrap();
        d.append_sessions(&[(0, 60, a.id, None)]).unwrap();
        d.append_sessions(&[(60, 120, a.id, None)]).unwrap();
        d.append_sessions(&[(120, 180, b.id, None), (180, 200, a.id, None)]).unwrap();
        assert_eq!(d.session_count(), 3);
        let rows = d.rows(0, 1000).unwrap();
        assert_eq!((rows[0].start, rows[0].end, rows[0].app_id), (0, 120, a.id));
        assert_eq!((rows[1].start, rows[1].end, rows[1].app_id), (120, 180, b.id));
        // A gap starts a new row.
        d.append_sessions(&[(500, 560, a.id, None)]).unwrap();
        assert_eq!(d.session_count(), 4);
    }

    #[test]
    fn rows_resolve_site_category_and_skip_hidden() {
        let mut d = db();
        let chrome = d.app_for("chrome.exe", "Chrome", cats::BROWSER).unwrap();
        let yt = d.site_for("YouTube", Some(cats::VIDEO)).unwrap();
        let plain = d.site_for("The Verge", None).unwrap();
        d.append_sessions(&[(0, 100, chrome.id, Some(yt.id)), (100, 200, chrome.id, Some(plain.id)), (200, 300, chrome.id, None)]).unwrap();
        let rows = d.rows(0, 1000).unwrap();
        assert_eq!(rows.iter().map(|r| r.category.as_str()).collect::<Vec<_>>(), vec![cats::VIDEO, cats::BROWSER, cats::BROWSER]);
        d.set_site_hidden(plain.id, true).unwrap();
        assert_eq!(d.rows(0, 1000).unwrap().len(), 2);
        d.set_app_hidden(chrome.id, true).unwrap();
        assert!(d.rows(0, 1000).unwrap().is_empty());
        // The range filter keeps sessions that overlap the range.
        d.set_app_hidden(chrome.id, false).unwrap();
        d.set_site_hidden(plain.id, false).unwrap();
        assert_eq!(d.rows(150, 250).unwrap().len(), 2);
        assert_eq!(d.rows(300, 400).unwrap().len(), 0);
    }

    #[test]
    fn custom_categories_and_deleting_one() {
        let d = db();
        let id = d.add_category("Study", 0x5b6fbb).unwrap();
        assert_eq!(id, "c1");
        let a = d.app_for("a.exe", "A", cats::OTHER).unwrap();
        d.set_app_category(a.id, &id).unwrap();
        let s = d.site_for("MDN", None).unwrap();
        d.set_site_category(s.id, Some(&id)).unwrap();
        d.set_limit("category", &id, 90).unwrap();
        assert_eq!(d.categories().unwrap(), vec![CategoryRow { id: id.clone(), name: "Study".into(), color: 0x5b6fbb }]);
        d.update_category(&id, "Learning", 0x058778).unwrap();
        assert_eq!(d.categories().unwrap()[0].name, "Learning");
        d.delete_category(&id).unwrap();
        assert!(d.categories().unwrap().is_empty());
        assert_eq!(d.apps().unwrap()[0].category, cats::OTHER);
        assert_eq!(d.sites().unwrap()[0].category, None);
        assert!(d.limits().unwrap().is_empty());
    }

    #[test]
    fn limits_are_upserted() {
        let d = db();
        d.set_limit("category", cats::GAMES, 120).unwrap();
        d.set_limit("category", cats::GAMES, 60).unwrap();
        d.set_limit("app", "7", 30).unwrap();
        let l = d.limits().unwrap();
        assert_eq!(l.len(), 2);
        assert_eq!(l.iter().find(|x| x.kind == "category").unwrap().minutes, 60);
        d.remove_limit("app", "7").unwrap();
        assert_eq!(d.limits().unwrap().len(), 1);
    }

    #[test]
    fn retention_removes_old_sessions_only() {
        let mut d = db();
        let a = d.app_for("a.exe", "A", cats::CODE).unwrap();
        d.append_sessions(&[(0, 100, a.id, None), (1000, 1100, a.id, None), (5000, 5100, a.id, None)]).unwrap();
        assert_eq!(d.apply_retention(1050).unwrap(), 1);
        assert_eq!(d.session_count(), 2);
        assert_eq!(d.apply_retention(0).unwrap(), 0);
        assert_eq!(d.first_start(), Some(1000));
    }

    #[test]
    fn delete_all_wipes_data_but_keeps_custom_categories() {
        let mut d = db();
        d.add_category("Study", 1).unwrap();
        let a = d.app_for("a.exe", "A", cats::CODE).unwrap();
        d.append_sessions(&[(0, 100, a.id, None)]).unwrap();
        d.delete_all().unwrap();
        assert_eq!(d.session_count(), 0);
        assert!(d.apps().unwrap().is_empty());
        assert_eq!(d.categories().unwrap().len(), 1);
        // And the database still works afterwards.
        let a = d.app_for("a.exe", "A", cats::CODE).unwrap();
        d.append_sessions(&[(0, 100, a.id, None)]).unwrap();
        assert_eq!(d.session_count(), 1);
    }

    #[test]
    fn meta_round_trip() {
        let d = db();
        assert_eq!(d.meta("k"), None);
        d.set_meta("k", "v").unwrap();
        d.set_meta("k", "w").unwrap();
        assert_eq!(d.meta("k").as_deref(), Some("w"));
    }

    #[test]
    fn csv_export_has_header_local_times_and_escaping() {
        let mut d = db();
        let a = d.app_for("a.exe", "My, \"App\"", cats::CODE).unwrap();
        let s = d.site_for("*private", None).unwrap();
        let evil = d.app_for("e.exe", "=cmd()", cats::OTHER).unwrap();
        // 2026-11-20 12:00:00 UTC
        let t0 = 1_795_262_400;
        d.append_sessions(&[(t0, t0 + 90, a.id, None), (t0 + 90, t0 + 100, a.id, Some(s.id)), (t0 + 200, t0 + 260, evil.id, None)]).unwrap();
        let rows = d.export_rows(t0 - 10, t0 + 1000).unwrap();
        assert_eq!(rows.len(), 3);
        let tz = FixedOffset::east_opt(2 * 3600).unwrap();
        let mut out = Vec::new();
        write_csv(&rows, &tz, &|c| c.to_uppercase(), &|s| if s == "*private" { "Private browsing".into() } else { s.into() }, &mut out).unwrap();
        let text = String::from_utf8(out).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "date,start,end,seconds,app,site,category");
        assert!(lines[1].starts_with(&format!("{},", chrono::DateTime::from_timestamp(t0, 0).unwrap().with_timezone(&tz).format("%Y-%m-%d"))));
        assert!(lines[1].contains("14:00:00,14:01:30,90,\"My, \"\"App\"\"\",,CODE"), "{}", lines[1]);
        assert!(lines[2].contains("Private browsing"));
        assert!(lines[3].contains(",'=cmd(),"), "{}", lines[3]);
    }

    #[test]
    fn export_respects_the_range() {
        let mut d = db();
        let a = d.app_for("a.exe", "A", cats::CODE).unwrap();
        d.append_sessions(&[(100, 200, a.id, None), (1000, 1100, a.id, None)]).unwrap();
        assert_eq!(d.export_rows(0, 500).unwrap().len(), 1);
        assert_eq!(d.export_rows(0, 5000).unwrap().len(), 2);
    }

    // ───────────── migration from version 1 ─────────────

    const V1_SCHEMA: &str = "
        CREATE TABLE apps(id INTEGER PRIMARY KEY, exe TEXT NOT NULL UNIQUE, name TEXT NOT NULL, category TEXT NOT NULL,
            manual INTEGER NOT NULL DEFAULT 0, hidden INTEGER NOT NULL DEFAULT 0);
        CREATE TABLE sites(id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE, category TEXT, hidden INTEGER NOT NULL DEFAULT 0);
        CREATE TABLE sessions(id INTEGER PRIMARY KEY, start INTEGER NOT NULL, end INTEGER NOT NULL, app_id INTEGER NOT NULL REFERENCES apps(id), site_id INTEGER REFERENCES sites(id));
        CREATE TABLE categories(n INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, color INTEGER NOT NULL);
        CREATE TABLE limits(kind TEXT NOT NULL, target TEXT NOT NULL, minutes INTEGER NOT NULL, PRIMARY KEY(kind, target));
        CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
        PRAGMA user_version=1;";

    const CL1: &str = r"C:\Program Files\WindowsApps\Claude_6.1.0.0_x64__abc\app\claude.exe";
    const CL2: &str = r"C:\Program Files\WindowsApps\Claude_18.2.0.0_x64__abc\app\claude.exe";
    const CL3: &str = r"C:\Program Files\WindowsApps\Claude_18.3.0.0_x64__abc\app\claude.exe";

    fn temp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("timelyx-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// A version 1 database file with duplicate rows: (id, exe, name, category, manual, hidden) and sessions (app, start, end).
    fn make_v1(dir: &Path, apps: &[(i64, &str, &str, &str, i64, i64)], sessions: &[(i64, i64, i64)]) {
        let c = Connection::open(dir.join("timelyx.db")).unwrap();
        c.execute_batch(V1_SCHEMA).unwrap();
        for a in apps {
            c.execute("INSERT INTO apps VALUES(?1,?2,?3,?4,?5,?6)", params![a.0, a.1, a.2, a.3, a.4, a.5]).unwrap();
        }
        for s in sessions {
            c.execute("INSERT INTO sessions(app_id,start,end) VALUES(?1,?2,?3)", [s.0, s.1, s.2]).unwrap();
        }
    }

    fn total_secs(d: &Db) -> i64 {
        d.conn.query_row("SELECT COALESCE(SUM(end-start),0) FROM sessions", [], |r| r.get(0)).unwrap()
    }

    #[test]
    fn migration_merges_duplicates_without_losing_a_second() {
        let dir = temp_dir("merge");
        make_v1(
            &dir,
            &[
                (1, CL1, "Claude", cats::OTHER, 0, 0),
                (2, CL2, "My assistant", cats::OTHER, 0, 1),
                (3, CL3, "Claude", cats::OFFICE, 1, 0),
                (4, r"C:\Windows\explorer.exe", "File Explorer", cats::SYSTEM, 0, 0),
            ],
            &[(1, 0, 100), (2, 200, 260), (3, 300, 330), (3, 400, 410), (4, 500, 520)],
        );
        let before = {
            let c = Connection::open(dir.join("timelyx.db")).unwrap();
            c.query_row("SELECT COUNT(*), SUM(end-start) FROM sessions", [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))).unwrap()
        };
        let d = Db::open(&dir).unwrap();
        let apps = d.apps().unwrap();
        assert_eq!(apps.len(), 2);
        let c = apps.iter().find(|a| a.name != "File Explorer").unwrap();
        assert_eq!(c.name, "My assistant");
        assert_eq!(c.category, cats::OFFICE);
        assert!(c.manual && c.hidden);
        assert_eq!(c.exe, CL3);
        assert_eq!((d.session_count(), total_secs(&d)), before);
        let per: i64 = d.conn.query_row("SELECT SUM(end-start) FROM sessions WHERE app_id=?1", [c.id], |r| r.get(0)).unwrap();
        assert_eq!(per, 100 + 60 + 30 + 10);
        // The copy exists and still holds the old rows.
        let b = Connection::open(dir.join(BACKUP_NAME)).unwrap();
        assert_eq!(b.query_row("SELECT COUNT(*) FROM apps", [], |r| r.get::<_, i64>(0)).unwrap(), 4);
        // Opening again changes nothing.
        drop(d);
        let d = Db::open(&dir).unwrap();
        assert_eq!(d.apps().unwrap().len(), 2);
        assert_eq!((d.session_count(), total_secs(&d)), before);
        // Looking the program up by a new version finds the same row.
        let again = d.app_for(r"C:\Program Files\WindowsApps\Claude_19.0.0.0_x64__abc\app\claude.exe", "Claude", cats::OTHER).unwrap();
        assert_eq!(again.id, c.id);
        assert_eq!(d.apps().unwrap().len(), 2);
        drop(d);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn migration_picks_the_latest_names_categories_and_the_smaller_limit() {
        let dir = temp_dir("pick");
        make_v1(
            &dir,
            &[
                (1, r"D:\a\Foo\foo.exe", "Old name", cats::OTHER, 0, 0),
                (2, r"E:\b\Foo\foo.exe", "New name", cats::CODE, 0, 0),
                (3, r"F:\c\Foo\foo.exe", "Foo", cats::OTHER, 0, 0),
            ],
            &[(1, 0, 10), (2, 100, 110), (3, 50, 60)],
        );
        {
            let c = Connection::open(dir.join("timelyx.db")).unwrap();
            c.execute_batch("INSERT INTO limits VALUES('app','1',90),('app','3',45),('category','code',60);INSERT INTO meta VALUES('limit:app:1','2026-12-01');").unwrap();
        }
        let d = Db::open(&dir).unwrap();
        let apps = d.apps().unwrap();
        assert_eq!(apps.len(), 1);
        // Two user names: the program whose session is the latest wins. Category: the automatic one that is not Other.
        assert_eq!(apps[0].name, "New name");
        assert_eq!(apps[0].category, cats::CODE);
        assert!(!apps[0].manual && !apps[0].hidden);
        let l = d.limits().unwrap();
        let id = apps[0].id.to_string();
        assert_eq!(l.iter().find(|x| x.kind == "app").map(|x| (x.target.clone(), x.minutes)), Some((id.clone(), 45)));
        assert_eq!(l.iter().filter(|x| x.kind == "app").count(), 1);
        assert_eq!(d.meta(&format!("limit:app:{id}")).as_deref(), Some("2026-12-01"));
        drop(d);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn migration_gives_generic_executables_their_folder_and_keeps_them_apart() {
        let dir = temp_dir("generic");
        make_v1(
            &dir,
            &[(1, r"D:\G\Foo Quest\game.exe", "Game", cats::GAMES, 0, 0), (2, r"D:\G\Bar Saga\game.exe", "Game", cats::GAMES, 0, 0)],
            &[(1, 0, 10), (2, 20, 50)],
        );
        let d = Db::open(&dir).unwrap();
        let mut names: Vec<String> = d.apps().unwrap().into_iter().map(|a| a.name).collect();
        names.sort();
        assert_eq!(names, vec!["Game (Bar Saga)", "Game (Foo Quest)"]);
        assert_eq!(d.session_count(), 2);
        drop(d);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn migration_runs_again_after_an_old_version_adds_rows() {
        let dir = temp_dir("again");
        make_v1(&dir, &[(1, CL1, "Claude", cats::OTHER, 0, 0)], &[(1, 0, 10)]);
        drop(Db::open(&dir).unwrap());
        {
            // The old version opens the database, sets user_version=1 and adds a row with no key.
            let c = Connection::open(dir.join("timelyx.db")).unwrap();
            c.execute_batch("PRAGMA user_version=1;").unwrap();
            c.execute("INSERT INTO apps(id,exe,name,category) VALUES(9,?1,'Claude','other')", [CL2]).unwrap();
            c.execute("INSERT INTO sessions(app_id,start,end) VALUES(9,100,130)", []).unwrap();
        }
        let d = Db::open(&dir).unwrap();
        assert_eq!(d.apps().unwrap().len(), 1);
        assert_eq!((d.session_count(), total_secs(&d)), (2, 40));
        drop(d);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn migration_is_rolled_back_when_it_cannot_be_checked() {
        let dir = temp_dir("rollback");
        make_v1(&dir, &[(1, CL1, "Claude", cats::OTHER, 0, 0), (2, CL2, "Claude", cats::OTHER, 0, 0)], &[(1, 0, 10), (2, 20, 40)]);
        {
            // A trigger that loses a session while they are moved makes the check fail.
            let c = Connection::open(dir.join("timelyx.db")).unwrap();
            c.execute_batch("CREATE TRIGGER lose AFTER UPDATE OF app_id ON sessions BEGIN DELETE FROM sessions WHERE id=new.id; END;").unwrap();
        }
        let d = Db::open(&dir).unwrap();
        // Still two programs and all the time: nothing changed, and the program works.
        assert_eq!(d.apps().unwrap().len(), 2);
        assert_eq!((d.session_count(), total_secs(&d)), (2, 30));
        let v: i64 = d.conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(v, 1);
        // Old rows are still found by the tracker.
        assert_eq!(d.app_for(CL1, "Claude", cats::OTHER).unwrap().id, 1);
        drop(d);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn migration_is_skipped_without_a_copy_and_empty_databases_are_fine() {
        let dir = temp_dir("nocopy");
        make_v1(&dir, &[(1, CL1, "Claude", cats::OTHER, 0, 0), (2, CL2, "Claude", cats::OTHER, 0, 0)], &[(1, 0, 10), (2, 20, 40)]);
        // A directory where the copy should go makes the copy impossible.
        std::fs::create_dir(dir.join(format!("{BACKUP_NAME}.tmp"))).unwrap();
        let d = Db::open(&dir).unwrap();
        assert_eq!(d.apps().unwrap().len(), 2);
        assert_eq!(d.session_count(), 2);
        drop(d);
        std::fs::remove_dir(dir.join(format!("{BACKUP_NAME}.tmp"))).unwrap();
        // Next time it works.
        let d = Db::open(&dir).unwrap();
        assert_eq!(d.apps().unwrap().len(), 1);
        drop(d);
        let _ = std::fs::remove_dir_all(dir);

        let dir = temp_dir("empty");
        make_v1(&dir, &[], &[]);
        let d = Db::open(&dir).unwrap();
        assert!(d.apps().unwrap().is_empty());
        assert!(!dir.join(BACKUP_NAME).exists());
        drop(d);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn delete_all_removes_the_copy_and_old_copies_expire() {
        let dir = temp_dir("copy");
        make_v1(&dir, &[(1, CL1, "Claude", cats::OTHER, 0, 0)], &[(1, 0, 10)]);
        let mut d = Db::open(&dir).unwrap();
        assert!(dir.join(BACKUP_NAME).exists());
        d.delete_all().unwrap();
        assert!(!dir.join(BACKUP_NAME).exists());
        drop(d);
        // A copy older than 14 days is removed on open; a fresh one stays.
        let f = dir.join(BACKUP_NAME);
        std::fs::write(&f, b"x").unwrap();
        drop(Db::open(&dir).unwrap());
        assert!(f.exists());
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(15 * 86_400);
        std::fs::File::options().write(true).open(&f).unwrap().set_modified(old).unwrap();
        drop(Db::open(&dir).unwrap());
        assert!(!f.exists());
        let _ = std::fs::remove_dir_all(dir);
    }
}
