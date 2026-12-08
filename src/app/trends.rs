//! Week and month: totals, stacked bars per day, the weekday-by-hour heatmap and the longest focus run.

use super::charts::{self, BarDay};
use super::data::{local_midnight, period_dates, same_wall_time, Span};
use super::today::titled_card;
use super::widgets::{self, Icon};
use super::{page, App};
use crate::engine::{day_start, weekday_index};
use crate::stats::{self, Focus};
use crate::theme::{self, Btn, Pal};
use crate::fmt;
use chrono::Datelike;
use eframe::egui::{self, Layout, Margin, RichText, Sense, Ui, vec2};
use std::sync::Arc;

/// Gaps up to this long between two sessions of one category still count as one focus run.
pub const FOCUS_GAP: i64 = 120;

pub struct TrendsModel {
    pub label: String,
    pub bars: Vec<BarDay>,
    pub total: i64,
    pub prev_total: i64,
    /// Days of the previous period that `prev_total` covers: all of them, or as many as have started in the
    /// current one when that is not over yet.
    pub prev_days: i64,
    /// The previous period is cut at the same day and time as the current one has reached.
    pub prev_partial: bool,
    pub days_counted: i64,
    pub by_cat: Vec<(String, i64)>,
    pub heat: [[i64; 24]; 7],
    pub focus: Option<Focus>,
    pub busiest: Option<(i64, i64)>,
}

pub struct TrendsState {
    pub span: Span,
    pub offset: i32,
    model: Option<((u64, Span, i32, i64, bool), Arc<TrendsModel>)>,
}

impl Default for TrendsState {
    fn default() -> Self {
        Self { span: Span::Week, offset: 0, model: None }
    }
}

impl App {
    fn trends_model(&mut self) -> Arc<TrendsModel> {
        let (span, offset) = (self.trends_view.span, self.trends_view.offset);
        let key = (self.version, span, offset, day_start(&chrono::Local, self.now), self.cfg.hide_system);
        if let Some((k, m)) = &self.trends_view.model {
            if *k == key {
                return m.clone();
            }
        }
        let sunday = self.sunday_first();
        let (d0, d1) = period_dates(span, offset, self.today, sunday);
        let (p0, p1) = period_dates(span, offset - 1, self.today, sunday);
        let (from, to, prev_from, prev_to) = (local_midnight(d0), local_midnight(d1), local_midnight(p0), local_midnight(p1));
        let rows = self.load_rows(prev_from, to);
        let days = stats::days(&chrono::Local, &rows, from, to);
        let lang = self.lang;
        let month_view = span == Span::Month;
        let today_start = day_start(&chrono::Local, self.now);
        let bars: Vec<BarDay> = days
            .iter()
            .map(|d| {
                let dt = chrono::DateTime::from_timestamp(d.start, 0).map(|u| u.with_timezone(&chrono::Local));
                let dom = dt.map(|x| x.day()).unwrap_or(1);
                let label = if month_view {
                    if dom == 1 || dom % 5 == 0 { dom.to_string() } else { String::new() }
                } else {
                    fmt::weekday_short(lang, weekday_index(&chrono::Local, d.start + 3600)).to_string()
                };
                BarDay {
                    label,
                    title: fmt::date_with_weekday(lang, d.start + 3600),
                    by_cat: d.by_cat.clone(),
                    total: d.total,
                    highlight: d.start == today_start,
                    clickable: d.start <= self.now,
                    date: dt.map(|x| x.date_naive()).unwrap_or(self.today),
                }
            })
            .collect();
        let total = stats::total(&rows, from, to);
        let win = prev_window(d0, d1, p0, p1, self.today, |day| same_wall_time(&chrono::Local, self.now, day));
        let prev_total = stats::total(&rows, prev_from, win.end(prev_to));
        // Days that have started count for the average; a past period counts all of its days.
        let days_counted = days.iter().filter(|d| d.start <= self.now).count().max(1) as i64;
        let busiest = days.iter().filter(|d| d.total > 0).max_by_key(|d| d.total).map(|d| (d.start, d.total));
        let model = TrendsModel {
            label: period_label(lang, span, d0, d1),
            bars,
            total,
            prev_total,
            prev_days: win.days,
            prev_partial: win.partial,
            days_counted,
            by_cat: stats::by_category(&rows, from, to),
            heat: stats::heatmap(&chrono::Local, &rows, from, to),
            focus: stats::longest_focus(&rows, from, to, FOCUS_GAP),
            busiest,
        };
        let m = Arc::new(model);
        self.trends_view.model = Some((key, m.clone()));
        m
    }

    pub(super) fn trends_view(&mut self, ui: &mut Ui, p: &Pal) {
        let t = self.s();
        let m = self.trends_model();
        let mut new_span = None;
        let mut step = 0;
        let mut current = false;
        let mut open_day = None;
        page(ui, p, t.nav_trends, None, |_| {}, |ui| {
            // Toolbar: week or month, the period, arrows.
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let sel = if self.trends_view.span == Span::Week { 0 } else { 1 };
                if let Some(i) = widgets::segmented(ui, "span", &[t.period_week, t.period_month], sel, p) {
                    new_span = Some(if i == 0 { Span::Week } else { Span::Month });
                }
                ui.add_space(8.0);
                if widgets::icon_button(ui, Icon::ChevronLeft, 32.0, p).on_hover_text(t.prev).clicked() {
                    step = -1;
                }
                ui.label(RichText::new(&m.label).font(theme::medium(15.0)).color(p.text));
                let at_present = self.trends_view.offset >= 0;
                if !at_present && widgets::icon_button(ui, Icon::ChevronRight, 32.0, p).on_hover_text(t.next).clicked() {
                    step = 1;
                }
                if !at_present && widgets::btn(ui, t.this_period, Btn::Secondary, p).clicked() {
                    current = true;
                }
            });
            ui.add_space(16.0);

            // Four figures.
            ui.spacing_mut().item_spacing.x = 16.0;
            ui.columns(4, |cols| {
                let basis = match (self.trends_view.span, m.prev_partial) {
                    (Span::Week, false) => fmt::Basis::PrevWeek,
                    (Span::Week, true) => fmt::Basis::PrevWeekToDate,
                    (Span::Month, false) => fmt::Basis::PrevMonth,
                    (Span::Month, true) => fmt::Basis::PrevMonthToDate,
                };
                let say = |c: Option<i32>| match c {
                    Some(c) => fmt::change_text(self.lang, c, basis),
                    None => t.no_comparison.to_string(),
                };
                // All four cards are as tall as the tallest: the height measured last frame is the minimum now.
                // Keyed by language and width: a wider window or a shorter language needs a fresh measurement.
                let id = cols[0].make_persistent_id(("trend-card-height", self.lang.code(), cols[0].available_width().round() as i32));
                let min_h = cols[0].ctx().data(|d| d.get_temp::<f32>(id)).unwrap_or(76.0);
                let tallest = std::cell::Cell::new(0.0f32);
                let card = |ui: &mut Ui, title: &str, value: &str, meta: &str| tallest.set(tallest.get().max(stat_card(ui, p, min_h, title, value, meta)));
                card(&mut cols[0], t.total, &fmt::duration(self.lang, m.total), &say(stats::change_percent(m.total, m.prev_total)));
                let avg = m.total / m.days_counted;
                card(&mut cols[1], t.avg_per_day, &fmt::duration(self.lang, avg), &say(stats::change_percent(avg, m.prev_total / m.prev_days.max(1))));
                match &m.focus {
                    Some(f) => {
                        let cat = self.cat.category(self.lang, &f.category);
                        card(&mut cols[2], t.longest_focus, &fmt::duration(self.lang, f.secs()), &format!("{} · {} {}", cat.name, fmt::date_short(self.lang, f.start), fmt::clock(f.start, self.h24())));
                    }
                    None => card(&mut cols[2], t.longest_focus, "–", t.focus_none),
                }
                match m.busiest {
                    Some((d, s)) => card(&mut cols[3], t.busiest_day, &fmt::duration(self.lang, s), &fmt::date_with_weekday(self.lang, d + 3600)),
                    None => card(&mut cols[3], t.busiest_day, "–", t.focus_none),
                }
                let ctx = cols[0].ctx().clone();
                if (ctx.data(|d| d.get_temp::<f32>(id)).unwrap_or(0.0) - tallest.get()).abs() > 0.5 {
                    ctx.data_mut(|d| d.insert_temp(id, tallest.get()));
                    ctx.request_repaint();
                }
            });
            ui.add_space(24.0);

            titled_card(ui, p, t.by_day, 0.0, |ui| {
                let color_of = |c: &str| widgets::rgb(self.cat.category(self.lang, c).color);
                let name_of = |c: &str| self.cat.category(self.lang, c).name;
                if let Some(i) = charts::stacked_bars(ui, p, self.lang, 240.0, &m.bars, &color_of, &name_of, t.click_details) {
                    open_day = Some(m.bars[i].date);
                }
                ui.add_space(12.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(18.0, 6.0);
                    for (c, secs) in m.by_cat.iter().take(9) {
                        let info = self.cat.category(self.lang, c);
                        charts::legend_chip(ui, p, self.lang, widgets::rgb(info.color), &info.name, *secs);
                    }
                });
            });
            ui.add_space(24.0);

            titled_card(ui, p, t.heatmap_title, 0.0, |ui| {
                let order: [usize; 7] = if self.sunday_first() { [6, 0, 1, 2, 3, 4, 5] } else { [0, 1, 2, 3, 4, 5, 6] };
                charts::heatmap(ui, p, self.lang, self.h24(), &m.heat, order);
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    theme::hint(ui, t.heatmap_hint, p);
                    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(t.more).font(theme::reg(12.0)).color(p.muted));
                        for k in (0..5).rev() {
                            let (r, _) = ui.allocate_exact_size(vec2(16.0, 12.0), Sense::hover());
                            let col = if k == 0 { p.raised } else { theme::mix(p.raised_hi, p.accent, (k as f32 / 4.0).sqrt()) };
                            ui.painter().rect_filled(r, 3.0, col);
                        }
                        ui.label(RichText::new(t.less).font(theme::reg(12.0)).color(p.muted));
                    });
                });
            });
        });
        // The period and offset stay as they are, so coming back to this tab shows the same weeks.
        if let Some(d) = open_day {
            self.open_day(d);
        }
        if let Some(s) = new_span {
            if s != self.trends_view.span {
                self.trends_view.span = s;
                self.trends_view.offset = 0;
            }
        }
        self.trends_view.offset = (self.trends_view.offset + step).min(0);
        if current {
            self.trends_view.offset = 0;
        }
    }
}

/// The part of the previous period a (possibly unfinished) period is compared with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PrevWindow {
    /// Days of the previous period that count for its average.
    pub days: i64,
    /// Cut at `cut`, not at the end of the previous period.
    pub partial: bool,
    cut: i64,
}

impl PrevWindow {
    /// The end of the compared time: the cut, or `prev_to` for a whole period.
    pub fn end(&self, prev_to: i64) -> i64 {
        if self.partial { self.cut.min(prev_to) } else { prev_to }
    }
}

/// The current period `d0..d1` is compared with the previous one `p0..p1`. While the current one is still
/// going, only as much of the previous one is taken as the current one has covered: the same number of days and
/// the same time of the last day (`at(day)` is now on the clock, moved onto `day`). A finished period is compared
/// with the whole previous one. Without this a week that is half over would be set against a whole week, and its
/// average against the whole week's days.
pub fn prev_window(d0: chrono::NaiveDate, d1: chrono::NaiveDate, p0: chrono::NaiveDate, p1: chrono::NaiveDate, today: chrono::NaiveDate, at: impl Fn(chrono::NaiveDate) -> i64) -> PrevWindow {
    let full = PrevWindow { days: (p1 - p0).num_days().max(1), partial: false, cut: 0 };
    if today < d0 || today >= d1 {
        return full;
    }
    let elapsed = (today - d0).num_days();
    let cut_day = p0 + chrono::Duration::days(elapsed);
    if cut_day >= p1 {
        return full;
    }
    PrevWindow { days: elapsed + 1, partial: true, cut: at(cut_day) }
}

fn period_label(lang: crate::i18n::Lang, span: Span, d0: chrono::NaiveDate, d1: chrono::NaiveDate) -> String {
    let last = d1 - chrono::Duration::days(1);
    match span {
        Span::Week => format!("{} {} – {} {}", d0.day(), fmt::month_short(lang, d0.month0() as usize), last.day(), fmt::month_short(lang, last.month0() as usize)),
        Span::Month => format!("{} {}", fmt::month_short(lang, d0.month0() as usize), d0.year()),
    }
}

/// One figure card. `min_h` pads it to the height of the tallest card; the return value is the height it needs by
/// itself, which is what the others are measured against.
fn stat_card(ui: &mut Ui, p: &Pal, min_h: f32, title: &str, value: &str, meta: &str) -> f32 {
    let mut pad = 0.0;
    let out = theme::card(p).inner_margin(Margin::same(16)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 4.0;
        // `ui.columns` lays its children out justified, which spreads the letters of a wrapped line apart.
        ui.with_layout(Layout::top_down(egui::Align::Min), |ui| {
            theme::hint(ui, title, p);
            ui.label(RichText::new(value).font(theme::mono(22.0)).color(p.text));
            ui.add(egui::Label::new(RichText::new(meta).font(theme::reg(12.0)).color(p.muted)).wrap());
        });
        // The frame is 32 taller than its content (the padding) plus the border; fill up to the common height.
        let used = ui.min_rect().height() + 32.0;
        if used < min_h {
            pad = min_h - used;
            ui.add_space(pad);
        }
    });
    out.response.rect.height() - pad
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn a_week_in_progress_is_compared_with_the_same_part_of_the_previous_week() {
        // Week of Mon 7 Dec; today is Wed 9 Dec, so three days have started.
        let (d0, d1, p0, p1) = (d(2026, 12, 7), d(2026, 12, 14), d(2026, 11, 30), d(2026, 12, 7));
        let w = prev_window(d0, d1, p0, p1, d(2026, 12, 9), |day| day.and_hms_opt(14, 30, 0).unwrap().and_utc().timestamp());
        assert!(w.partial);
        assert_eq!(w.days, 3, "the average of the previous week is over the same three days, not seven");
        // The cut is 14:30 on Wednesday 2 Dec, inside the previous week.
        let prev_to = p1.and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp();
        assert_eq!(w.end(prev_to), d(2026, 12, 2).and_hms_opt(14, 30, 0).unwrap().and_utc().timestamp());
    }

    #[test]
    fn a_finished_period_is_compared_with_the_whole_previous_one() {
        let (d0, d1, p0, p1) = (d(2026, 11, 30), d(2026, 12, 7), d(2026, 11, 23), d(2026, 11, 30));
        let w = prev_window(d0, d1, p0, p1, d(2026, 12, 9), |_| 0);
        assert!(!w.partial);
        assert_eq!(w.days, 7);
        assert_eq!(w.end(12345), 12345);
    }

    #[test]
    fn a_long_month_in_progress_is_cut_at_the_end_of_a_shorter_previous_one() {
        // 31 March against February (28 days): on the 30th, the 30th day of February does not exist.
        let (d0, d1, p0, p1) = (d(2026, 3, 1), d(2026, 4, 1), d(2026, 2, 1), d(2026, 3, 1));
        let w = prev_window(d0, d1, p0, p1, d(2026, 3, 30), |_| 0);
        assert!(!w.partial);
        assert_eq!(w.days, 28);
        let w = prev_window(d0, d1, p0, p1, d(2026, 3, 10), |day| day.and_hms_opt(9, 0, 0).unwrap().and_utc().timestamp());
        assert!(w.partial && w.days == 10);
    }
}
