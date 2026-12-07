//! Built-in classification of programs: which category an executable belongs to and what to call it.
//! Rules go by the executable name and path only; window titles are never used here, except to
//! tell a terminal running vim from a plain terminal.

use crate::cats;

/// File name of a path without directories or `.exe`, lower case. Both separators are understood, so
/// Windows paths work on every platform (and in tests).
pub fn stem(path: &str) -> String {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    let lower = name.to_lowercase();
    lower.strip_suffix(".exe").map(str::to_string).unwrap_or(lower)
}

fn lower_path(path: &str) -> String {
    path.replace('\\', "/").to_lowercase()
}

const BROWSERS: &[&str] = &[
    "chrome", "msedge", "firefox", "opera", "opera_gx", "brave", "vivaldi", "yandex", "arc", "zen", "chromium", "librewolf",
    "waterfox", "floorp", "thorium", "iexplore", "google-chrome", "google-chrome-stable", "chromium-browser", "microsoft-edge",
    "microsoft-edge-stable", "brave-browser", "firefox-bin", "firefox-esr", "vivaldi-bin", "zen-browser", "epiphany", "falkon",
    "chrome_proxy", "operagx", "tor browser", "msedge_proxy", "yandexbrowser",
];

const CODE: &[&str] = &[
    "code", "code - insiders", "cursor", "windsurf", "devenv", "sublime_text", "sublime_merge", "notepad++", "zed", "idea64", "idea",
    "pycharm64", "pycharm", "webstorm64", "webstorm", "clion64", "clion", "rider64", "rider", "goland64", "goland", "phpstorm64",
    "phpstorm", "datagrip64", "datagrip", "rubymine64", "rubymine", "rustrover64", "rustrover", "dataspell64", "studio64",
    "studio", "fleet", "appcode", "eclipse", "netbeans", "atom", "vscodium", "codium", "kate", "emacs", "gvim", "nvim-qt",
    "godot", "unity", "unrealeditor", "githubdesktop", "gitkraken", "sourcetree", "postman", "dbeaver", "docker desktop",
    "insomnia", "heidisql", "ssms", "azuredatastudio", "arduino ide", "arduino-ide", "gedit", "gnome-builder", "geany",
];

const COMMUNICATION: &[&str] = &[
    "telegram", "discord", "slack", "teams", "ms-teams", "msteams", "zoom", "whatsapp", "signal", "skype", "viber", "element",
    "mattermost", "thunderbird", "outlook", "olk", "webex", "ciscocollabhost", "telegram-desktop", "discordptb", "discordcanary",
    "vesktop", "legcord", "evolution", "geary", "caprine",
];

const VIDEO: &[&str] = &[
    "vlc", "mpv", "mpc-hc", "mpc-hc64", "mpc-be", "mpc-be64", "potplayer", "potplayermini", "potplayermini64", "wmplayer",
    "microsoft.media.player", "spotify", "itunes", "foobar2000", "yandexmusic", "obs64", "obs32", "obs", "obs-studio", "kodi",
    "plex", "plexamp", "tidal", "deezer", "musicbee", "audacious", "rhythmbox", "celluloid", "totem", "smplayer", "streamlabs obs",
];

const OFFICE: &[&str] = &[
    "winword", "excel", "powerpnt", "onenote", "msaccess", "mspub", "soffice", "soffice.bin", "libreoffice", "obsidian", "notion",
    "evernote", "acrobat", "acrord32", "acrord64", "foxitreader", "foxitpdfreader", "sumatrapdf", "okular", "evince", "typora",
    "logseq", "wps", "wpsoffice", "et", "wpp", "onlyoffice", "desktopeditors", "calibre", "ebook-viewer", "todoist", "ticktick",
    "notepad", "joplin", "zotero", "xournalpp", "libreoffice-writer", "lowriter", "localc", "loimpress", "masterpdfeditor",
];

const DESIGN: &[&str] = &[
    "figma", "photoshop", "illustrator", "indesign", "afterfx", "adobe premiere pro", "premiere", "blender", "gimp", "gimp-2.10",
    "gimp-3.0", "krita", "inkscape", "affinity photo", "affinity designer", "affinity publisher", "resolve", "mspaint",
    "paintdotnet", "clipstudiopaint", "lightroom", "xd", "cinema 4d", "3dsmax", "maya", "zbrush", "aseprite", "fusion360",
    "audacity", "ableton live", "fl64", "fl", "reaper", "sketchup", "scribus", "darktable", "rawtherapee", "kdenlive", "shotcut",
    "openshot", "olive", "handbrake", "canva", "lunacy", "penpot",
];

const SYSTEM: &[&str] = &[
    "explorer", "windowsterminal", "wt", "cmd", "powershell", "powershell_ise", "pwsh", "conhost", "openconsole", "alacritty",
    "wezterm-gui", "wezterm", "kitty", "mintty", "terminal", "gnome-terminal", "gnome-terminal-server", "konsole", "xterm",
    "tilix", "foot", "terminator", "ptyxis", "systemsettings", "taskmgr", "regedit", "control", "mmc", "applicationframehost",
    "searchhost", "searchapp", "startmenuexperiencehost", "shellexperiencehost", "lockapp", "logonui", "nautilus", "dolphin",
    "thunar", "nemo", "pcmanfm", "caja", "gnome-control-center", "gnome-system-monitor", "msiexec", "snippingtool",
    "screenclippingtool", "calc", "perfmon", "resmon", "eventvwr", "compmgmt", "diskmgmt", "services", "winver", "dwm",
    "textinputhost", "searchui", "sihost", "systeminformer", "processhacker", "procexp", "procexp64", "winrar", "7zfm",
    "peazip", "ark", "file-roller", "gnome-calculator",
];

const GAMES: &[&str] = &[
    "steam", "steamwebhelper", "epicgameslauncher", "galaxyclient", "battle.net", "battlenet", "ubisoftconnect", "upc",
    "eadesktop", "origin", "riotclientservices", "riotclientux", "leagueclientux", "leagueclient", "valorant", "valorant-win64-shipping",
    "minecraftlauncher", "minecraft", "minecraft-launcher", "prismlauncher", "robloxplayerbeta", "robloxplayer", "genshinimpact",
    "yuanshen", "dota2", "cs2", "csgo", "hl2", "gta5", "fortniteclient-win64-shipping", "wow", "wowclassic", "overwatch",
    "r5apex", "eldenring", "cyberpunk2077", "witcher3", "starfield", "lutris", "heroic", "bottles", "retroarch", "pcsx2-qt",
    "rpcs3", "yuzu", "ryujinx", "dolphin-emu", "citra-qt", "xemu", "playnite.desktopapp", "playnite.fullscreenapp", "goggalaxy",
    "gog galaxy", "xboxapp", "gamingapp", "wotblitz", "worldoftanks", "warthunder", "aces",
];

const TERMINALS: &[&str] = &[
    "windowsterminal", "wt", "cmd", "powershell", "pwsh", "conhost", "openconsole", "alacritty", "wezterm-gui", "wezterm", "kitty",
    "mintty", "terminal", "gnome-terminal", "gnome-terminal-server", "konsole", "xterm", "tilix", "foot", "terminator", "ptyxis",
];

pub fn is_browser(path: &str) -> bool {
    let s = stem(path);
    if s == "browser" {
        // Yandex Browser ships as a bare `browser.exe`.
        return lower_path(path).contains("yandex");
    }
    if s == "firefox" || s == "chrome" {
        return true;
    }
    BROWSERS.contains(&s.as_str())
}

pub fn is_terminal(path: &str) -> bool {
    TERMINALS.contains(&stem(path).as_str())
}

/// Is the path inside the library folder of a game store or launcher?
pub fn is_game_path(path: &str) -> bool {
    let p = lower_path(path);
    const MARKS: &[&str] = &[
        "/steamapps/common/",
        "/steamapps/",
        "/epic games/",
        "/epicgames/",
        "/gog galaxy/games/",
        "/gog games/",
        "/goggames/",
        "/battle.net/",
        "/battle.net games/",
        "/blizzard/",
        "/ea games/",
        "/electronic arts/",
        "/origin games/",
        "/ubisoft game launcher/games/",
        "/ubisoft/ubisoft game launcher/games/",
        "/riot games/",
        "/xboxgames/",
        "/.steam/",
        "/steam/steamapps/",
        "/lutris/",
        "/games/heroic/",
        "/heroic/",
    ];
    MARKS.iter().any(|m| p.contains(m))
}

/// The built-in category of an executable.
pub fn classify(path: &str) -> &'static str {
    if is_browser(path) {
        return cats::BROWSER;
    }
    let s = stem(path);
    let s = s.as_str();
    // A game library folder beats the name: a tool called `code.exe` inside `steamapps\common` is part of a game.
    if is_game_path(path) {
        return cats::GAMES;
    }
    for (list, cat) in [
        (CODE, cats::CODE),
        (COMMUNICATION, cats::COMMUNICATION),
        (VIDEO, cats::VIDEO),
        (OFFICE, cats::OFFICE),
        (DESIGN, cats::DESIGN),
        (GAMES, cats::GAMES),
        (SYSTEM, cats::SYSTEM),
    ] {
        if list.contains(&s) {
            return cat;
        }
    }
    if s.starts_with("jetbrains") || s.starts_with("libreoffice") {
        return if s.starts_with("jetbrains") { cats::CODE } else { cats::OFFICE };
    }
    cats::OTHER
}

/// Does a terminal title look like an editor session (nvim, vim, helix)? Only used to pick a category;
/// the title itself is never stored.
pub fn title_looks_like_vim(title: &str) -> bool {
    title
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| matches!(w, "nvim" | "vim" | "neovim" | "helix"))
}

const NAMES: &[(&str, &str)] = &[
    ("chrome", "Google Chrome"),
    ("google-chrome", "Google Chrome"),
    ("google-chrome-stable", "Google Chrome"),
    ("msedge", "Microsoft Edge"),
    ("microsoft-edge", "Microsoft Edge"),
    ("microsoft-edge-stable", "Microsoft Edge"),
    ("firefox", "Firefox"),
    ("firefox-bin", "Firefox"),
    ("opera", "Opera"),
    ("opera_gx", "Opera GX"),
    ("brave", "Brave"),
    ("brave-browser", "Brave"),
    ("vivaldi", "Vivaldi"),
    ("vivaldi-bin", "Vivaldi"),
    ("yandex", "Yandex Browser"),
    ("browser", "Yandex Browser"),
    ("zen", "Zen Browser"),
    ("arc", "Arc"),
    ("code", "Visual Studio Code"),
    ("code - insiders", "VS Code Insiders"),
    ("cursor", "Cursor"),
    ("devenv", "Visual Studio"),
    ("sublime_text", "Sublime Text"),
    ("notepad++", "Notepad++"),
    ("idea64", "IntelliJ IDEA"),
    ("idea", "IntelliJ IDEA"),
    ("pycharm64", "PyCharm"),
    ("pycharm", "PyCharm"),
    ("webstorm64", "WebStorm"),
    ("clion64", "CLion"),
    ("rider64", "Rider"),
    ("goland64", "GoLand"),
    ("phpstorm64", "PhpStorm"),
    ("datagrip64", "DataGrip"),
    ("rubymine64", "RubyMine"),
    ("rustrover64", "RustRover"),
    ("studio64", "Android Studio"),
    ("explorer", "File Explorer"),
    ("windowsterminal", "Windows Terminal"),
    ("wt", "Windows Terminal"),
    ("cmd", "Command Prompt"),
    ("powershell", "PowerShell"),
    ("pwsh", "PowerShell"),
    ("conhost", "Console"),
    ("applicationframehost", "Windows app"),
    ("systemsettings", "Settings"),
    ("taskmgr", "Task Manager"),
    ("winword", "Word"),
    ("excel", "Excel"),
    ("powerpnt", "PowerPoint"),
    ("onenote", "OneNote"),
    ("outlook", "Outlook"),
    ("olk", "Outlook"),
    ("teams", "Microsoft Teams"),
    ("ms-teams", "Microsoft Teams"),
    ("msteams", "Microsoft Teams"),
    ("telegram", "Telegram"),
    ("telegram-desktop", "Telegram"),
    ("discord", "Discord"),
    ("slack", "Slack"),
    ("zoom", "Zoom"),
    ("whatsapp", "WhatsApp"),
    ("spotify", "Spotify"),
    ("vlc", "VLC"),
    ("mpv", "mpv"),
    ("obs64", "OBS Studio"),
    ("obs", "OBS Studio"),
    ("photoshop", "Photoshop"),
    ("illustrator", "Illustrator"),
    ("figma", "Figma"),
    ("blender", "Blender"),
    ("steam", "Steam"),
    ("steamwebhelper", "Steam"),
    ("epicgameslauncher", "Epic Games Launcher"),
    ("soffice", "LibreOffice"),
    ("soffice.bin", "LibreOffice"),
    ("mspaint", "Paint"),
    ("notepad", "Notepad"),
    ("gnome-terminal-server", "GNOME Terminal"),
    ("gnome-terminal", "GNOME Terminal"),
    ("konsole", "Konsole"),
    ("nautilus", "Files"),
];

/// A readable name for an executable: the known name, otherwise the file name with a capital letter.
pub fn display_name(path: &str) -> String {
    let s = stem(path);
    if s == "browser" && !lower_path(path).contains("yandex") {
        return "Browser".into();
    }
    if let Some((_, n)) = NAMES.iter().find(|(k, _)| *k == s) {
        return (*n).to_string();
    }
    let cleaned: String = s.chars().map(|c| if c == '_' || c == '-' || c == '.' { ' ' } else { c }).collect();
    let cleaned = cleaned.trim();
    let mut it = cleaned.chars();
    match it.next() {
        Some(f) => f.to_uppercase().collect::<String>() + it.as_str(),
        None => path.to_string(),
    }
}

/// Executable names that say nothing about the program: two different programs can ship a `launcher.exe`.
const GENERIC: &[&str] = &[
    "launcher", "game", "app", "main", "start", "client", "setup", "install", "installer", "update", "updater", "browser", "run", "play",
    "loader", "bootstrap", "bootstrapper", "server", "service", "helper", "agent", "uninstall", "uninstaller", "unins000", "config",
    "application", "program",
];

/// Folders that are part of a layout, not the name of a program: skipped when looking for the program folder.
const SKIP_DIRS: &[&str] = &[
    "bin", "bin64", "bin32", "x64", "x86", "x86_64", "amd64", "arm64", "win64", "win32", "binaries", "release", "debug", "app", "apps",
    "current", "application", "lib", "libs", "resources", "live", "game", "shipping", "dist", "out", "target", "build",
];

/// Folders above which no program name can be found.
const BOUNDARY_DIRS: &[&str] = &[
    "program files", "program files (x86)", "programs", "appdata", "local", "roaming", "users", "usr", "opt", "home", "share", "system32",
    "syswow64", "windows", "packages", "programdata", "mnt", "media",
];

/// Does a folder name look like a version (`1.2.3`, `app-1.2.3`, `v2`)?
fn is_version_dir(name: &str) -> bool {
    let n = name.to_lowercase();
    let n = n.strip_prefix("app-").or_else(|| n.strip_prefix("app_")).unwrap_or(&n);
    let n = n.strip_prefix('v').unwrap_or(n);
    !n.is_empty() && n.chars().any(|c| c.is_ascii_digit()) && n.chars().all(|c| c.is_ascii_digit() || c == '.' || c == '_' || c == '-')
}

/// The closest folder above the executable that names the program (never a version or a layout folder).
/// For Microsoft Store packages it is the package name without version, architecture and publisher.
fn program_folder(path: &str) -> String {
    let norm = path.replace('\\', "/");
    let parts: Vec<&str> = norm.split('/').collect();
    if parts.len() < 2 {
        return String::new();
    }
    let dirs = &parts[..parts.len() - 1];
    if let Some(i) = dirs.iter().position(|d| d.eq_ignore_ascii_case("windowsapps")) {
        if let Some(pkg) = dirs.get(i + 1) {
            return pkg.split('_').next().unwrap_or(pkg).to_string();
        }
    }
    for d in dirs.iter().rev() {
        let l = d.to_lowercase();
        if d.is_empty() || (d.len() == 2 && d.ends_with(':')) || is_version_dir(d) || SKIP_DIRS.contains(&l.as_str()) {
            continue;
        }
        if BOUNDARY_DIRS.contains(&l.as_str()) {
            return String::new();
        }
        return (*d).to_string();
    }
    String::new()
}

fn split_vim(path: &str) -> (&str, bool) {
    match path.strip_suffix("#vim") {
        Some(p) => (p, true),
        None => (path, false),
    }
}

fn is_generic(path: &str) -> bool {
    let s = stem(path);
    if s == "browser" {
        return !lower_path(path).contains("yandex");
    }
    GENERIC.contains(&s.as_str())
}

/// What identifies a program in the database: the same for every version of it, every folder it is installed in and
/// every executable that carries the same standard name. Executables with an uninformative name (`launcher`, `game`)
/// are told apart by the program folder. A path ending in `#vim` is a terminal running an editor.
pub fn app_key(path: &str) -> String {
    let (p, vim) = split_vim(path);
    let mut key = if is_generic(p) {
        let folder = program_folder(p).to_lowercase();
        if folder.is_empty() {
            format!("exe:{}", stem(p))
        } else {
            format!("exe:{}@{}", stem(p), folder)
        }
    } else {
        display_name(p).to_lowercase()
    };
    if vim {
        key.push_str("#vim");
    }
    key
}

/// The name a program gets the first time it is seen (the user may rename it later).
pub fn app_name(path: &str) -> String {
    let (p, vim) = split_vim(path);
    let mut name = display_name(p);
    if is_generic(p) {
        let folder = program_folder(p);
        if !folder.is_empty() {
            name = format!("{name} ({folder})");
        }
    }
    if vim {
        name.push_str(" (Vim)");
    }
    name
}

/// The name programs got before keys existed (for telling a rename by the user from a standard name).
pub fn legacy_name(path: &str) -> String {
    let (p, vim) = split_vim(path);
    if vim {
        format!("{} (Vim)", display_name(p))
    } else {
        display_name(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_key_merges_versions_and_folders() {
        let same: &[&[&str]] = &[
            &[
                r"C:\Program Files\WindowsApps\Claude_6.28899.6.0_x64__pzs8sxrjxfjjc\app\claude.exe",
                r"C:\Program Files\WindowsApps\Claude_18.19841.0.0_x64__pzs8sxrjxfjjc\app\claude.exe",
                r"C:\Program Files\WindowsApps\Claude_18.35363.2.0_x64__pzs8sxrjxfjjc\app\claude.exe",
            ],
            &[
                r"C:\Users\demo\AppData\Local\Discord\app-1.0.9269\Discord.exe",
                r"C:\Users\demo\AppData\Local\Discord\app-1.0.9271\Discord.exe",
            ],
            &[
                r"C:\Users\demo\AppData\Local\CapCut\Apps\9.8.0.4213\CapCut.exe",
                r"C:\Users\demo\AppData\Local\CapCut\Apps\9.9.0.4252\CapCut.exe",
            ],
            &[r"C:\Users\demo\AppData\Roaming\NIMVORO\Apps\Planora\Planora.exe", r"E:\x\planora\target\release\Planora.exe"],
            &[r"C:\Program Files (x86)\Epic Games\Launcher\EpicGamesLauncher.exe", r"C:\Users\demo\AppData\Local\EpicGamesLauncher.exe"],
            &[r"D:\A\NIMVORO\nimvoro.exe", r"D:\_A\NIMVORO\nimvoro.exe"],
            &[r"C:\Program Files\java-runtime-a\bin\javaw.exe", r"C:\Program Files\java-runtime-b\bin\javaw.exe"],
            &[r"C:\Steam\steam.exe", r"C:\Steam\bin\cef\steamwebhelper.exe"],
            &[r"C:\x\teams.exe", r"C:\y\ms-teams.exe"],
            &["/usr/lib/code/code", "/opt/vscode/Code"],
        ];
        for g in same {
            let k = app_key(g[0]);
            for p in *g {
                assert_eq!(app_key(p), k, "{p}");
            }
        }
        assert_ne!(app_key(r"C:\x\vim.exe"), app_key(r"C:\x\vim.exe#vim"));
        assert_eq!(app_name(r"C:\x\WindowsTerminal.exe#vim"), "Windows Terminal (Vim)");
    }

    #[test]
    fn app_key_keeps_generic_executables_apart() {
        let a = r"D:\Games\Foo Quest\game.exe";
        let b = r"D:\Games\Bar Saga\bin\x64\game.exe";
        assert_ne!(app_key(a), app_key(b));
        assert_ne!(app_key(r"C:\Program Files\Foo\launcher.exe"), app_key(r"C:\Program Files\Bar\launcher.exe"));
        assert_eq!(app_key(r"C:\Program Files\Foo\app-1.2.3\launcher.exe"), app_key(r"C:\Program Files\Foo\app-1.2.4\launcher.exe"));
        assert_eq!(app_name(r"C:\Program Files\Foo\launcher.exe"), "Launcher (Foo)");
        assert_eq!(app_name(b), "Game (Bar Saga)");
        assert_eq!(app_name("/home/u/Games/Foo/bin/launcher"), "Launcher (Foo)");
        assert_ne!(app_key("/home/u/Games/Foo/start"), app_key("/home/u/Games/Bar/start"));
        // A plain browser.exe is not Yandex.
        assert_ne!(app_key(r"C:\A\browser.exe"), app_key(r"C:\Yandex\YandexBrowser\Application\browser.exe"));
    }

    #[test]
    fn stem_handles_both_separators_and_exe() {
        assert_eq!(stem(r"C:\Program Files\Google\Chrome\Application\chrome.EXE"), "chrome");
        assert_eq!(stem("/usr/bin/firefox"), "firefox");
        assert_eq!(stem("Code - Insiders.exe"), "code - insiders");
    }

    #[test]
    fn browsers_are_recognised() {
        for p in [
            r"C:\Program Files\Google\Chrome\Application\chrome.exe",
            r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
            r"C:\Program Files\Mozilla Firefox\firefox.exe",
            r"C:\Users\a\AppData\Local\Programs\Opera\opera.exe",
            r"C:\Users\a\AppData\Local\BraveSoftware\Brave-Browser\Application\brave.exe",
            r"C:\Users\a\AppData\Local\Vivaldi\Application\vivaldi.exe",
            r"C:\Users\a\AppData\Local\Yandex\YandexBrowser\Application\browser.exe",
            "/usr/bin/google-chrome-stable",
            "/opt/zen/zen",
        ] {
            assert!(is_browser(p), "{p}");
            assert_eq!(classify(p), cats::BROWSER, "{p}");
        }
        assert!(!is_browser(r"C:\Tools\browser.exe"));
    }

    #[test]
    fn code_editors_and_ides() {
        for p in [
            r"C:\Users\a\AppData\Local\Programs\Microsoft VS Code\Code.exe",
            r"C:\Users\a\AppData\Local\Programs\cursor\Cursor.exe",
            r"C:\Program Files\JetBrains\IntelliJ IDEA 2026.1\bin\idea64.exe",
            r"C:\Program Files\JetBrains\PyCharm\bin\pycharm64.exe",
            r"C:\Program Files\Microsoft Visual Studio\2022\Community\Common7\IDE\devenv.exe",
            r"C:\Program Files\Android\Android Studio\bin\studio64.exe",
            r"C:\Program Files\Sublime Text\sublime_text.exe",
            r"C:\Program Files\Notepad++\notepad++.exe",
        ] {
            assert_eq!(classify(p), cats::CODE, "{p}");
        }
    }

    #[test]
    fn other_built_in_categories() {
        assert_eq!(classify(r"C:\Users\a\AppData\Roaming\Telegram Desktop\Telegram.exe"), cats::COMMUNICATION);
        assert_eq!(classify(r"C:\Users\a\AppData\Local\Discord\app-1.0.9\Discord.exe"), cats::COMMUNICATION);
        assert_eq!(classify(r"C:\Program Files\VideoLAN\VLC\vlc.exe"), cats::VIDEO);
        assert_eq!(classify(r"C:\Users\a\AppData\Roaming\Spotify\Spotify.exe"), cats::VIDEO);
        assert_eq!(classify(r"C:\Program Files\Microsoft Office\root\Office16\WINWORD.EXE"), cats::OFFICE);
        assert_eq!(classify(r"C:\Users\a\AppData\Local\Obsidian\Obsidian.exe"), cats::OFFICE);
        assert_eq!(classify(r"C:\Program Files\Adobe\Adobe Photoshop 2026\Photoshop.exe"), cats::DESIGN);
        assert_eq!(classify(r"C:\Program Files\Blender Foundation\Blender 4.2\blender.exe"), cats::DESIGN);
        assert_eq!(classify(r"C:\Windows\explorer.exe"), cats::SYSTEM);
        assert_eq!(classify(r"C:\Program Files\WindowsApps\Microsoft.WindowsTerminal\WindowsTerminal.exe"), cats::SYSTEM);
        assert_eq!(classify(r"C:\Tools\mystery.exe"), cats::OTHER);
    }

    #[test]
    fn steam_and_other_library_paths_are_games() {
        for p in [
            r"C:\Program Files (x86)\Steam\steamapps\common\Hades\Hades.exe",
            r"D:\SteamLibrary\steamapps\common\Some Game\game.exe",
            r"C:\Program Files\Epic Games\Fortnite\FortniteGame\Binaries\Win64\FortniteClient-Win64-Shipping.exe",
            r"C:\GOG Games\Witcher\witcher.exe",
            r"C:\Program Files (x86)\Battle.net\Battle.net.exe",
            r"C:\Program Files\EA Games\Apex\r5apex.exe",
            r"C:\Program Files\Ubisoft\Ubisoft Game Launcher\games\Far Cry 6\FC6.exe",
            r"C:\Riot Games\VALORANT\live\VALORANT.exe",
            "/home/u/.local/share/Steam/steamapps/common/Hades/hades",
        ] {
            assert!(is_game_path(p), "{p}");
            assert_eq!(classify(p), cats::GAMES, "{p}");
        }
        assert!(!is_game_path(r"C:\Program Files\Mozilla Firefox\firefox.exe"));
        // The Steam client itself sits outside steamapps but is still a games program.
        assert_eq!(classify(r"C:\Program Files (x86)\Steam\steam.exe"), cats::GAMES);
    }

    #[test]
    fn terminals_and_vim_titles() {
        assert!(is_terminal(r"C:\Program Files\WindowsApps\x\WindowsTerminal.exe"));
        assert!(!is_terminal(r"C:\Windows\explorer.exe"));
        assert!(title_looks_like_vim("nvim main.rs"));
        assert!(title_looks_like_vim("main.rs - NVIM"));
        assert!(title_looks_like_vim("vim ~/notes.txt"));
        assert!(!title_looks_like_vim("cargo build"));
        assert!(!title_looks_like_vim("C:\\Windows\\system32\\cmd.exe"));
    }

    #[test]
    fn names_are_readable() {
        assert_eq!(display_name(r"C:\x\Code.exe"), "Visual Studio Code");
        assert_eq!(display_name(r"C:\x\msedge.exe"), "Microsoft Edge");
        assert_eq!(display_name(r"C:\x\some_tool-name.exe"), "Some tool name");
        assert_eq!(display_name(r"C:\Users\a\AppData\Local\Yandex\Application\browser.exe"), "Yandex Browser");
    }
}
