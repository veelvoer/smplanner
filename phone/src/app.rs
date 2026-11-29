//! Smart Planner: today's lessons and the next one, the week, absent teachers, and the settings (calendar link,
//! watch, theme, updates). Material 3 Expressive, like Oxide Remote and Hearth.
use std::{
    path::PathBuf,
    sync::mpsc::{channel, Receiver},
    time::{Duration, Instant},
};

use egui::{Pos2, Rect, RichText, Ui};
use smplanner_core::{absence, plan, time, update, Lesson, Snapshot};

use crate::{
    platform, sync,
    store::Store,
    theme::*,
    ui::{self, ic, tap, Kind},
};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const SOURCE: &str = "https://github.com/veelvoer/smplanner";
const RELEASES: &str = "https://github.com/veelvoer/smplanner/releases.atom";

#[derive(Default)]
struct Update {
    rx: Option<Receiver<Check>>,
    latest: Option<(String, String)>,
    error: Option<String>,
    checked: bool,
}

type Check = Result<(Option<(String, String)>, Option<(String, String)>), String>;

pub struct App {
    dir: PathBuf,
    campus: bool,
    go_planner: bool,
    store: Store,
    snap: Snapshot,
    /// 0 planner, 1 absent teachers, 2 settings
    tab: usize,
    /// 0 today, 1 this week
    range: usize,
    feed_in: String,
    abs_in: String,
    syncing: Option<Receiver<Result<Snapshot, String>>>,
    sync_error: Option<String>,
    toast: Option<(String, Instant)>,
    ctx: egui::Context,
    insets: [f32; 5],
    last_platform: Instant,
    last_theme: Instant,
    last_auto: Instant,
    pal: Pal,
    update: Update,
    last_view: Option<usize>,
    epoch: u64,
}

fn mins_text(m: i64) -> String {
    if m < 1 {
        "now".into()
    } else if m < 60 {
        format!("in {m} min")
    } else if m < 24 * 60 {
        format!("in {} h {} min", m / 60, m % 60)
    } else {
        format!("in {} days", m / (24 * 60))
    }
}

impl App {
    pub fn new(ctx: &egui::Context, dir: PathBuf) -> Self {
        fonts(ctx);
        let store = Store::load(dir.clone());
        let snap = std::fs::read_to_string(store.snapshot_path()).map(|t| Snapshot::from_json(&t)).unwrap_or_default();
        let mut a = Self {
            campus: sync::logged_in(&dir),
            go_planner: false,
            dir,
            feed_in: store.s.feed_url.clone(),
            abs_in: store.s.absence_url.clone(),
            tab: if store.s.feed_url.is_empty() { 2 } else { 0 },
            store,
            snap,
            range: 0,
            syncing: None,
            sync_error: None,
            toast: None,
            ctx: ctx.clone(),
            insets: [0.0; 5],
            last_platform: Instant::now() - Duration::from_secs(10),
            last_theme: Instant::now() - Duration::from_secs(10),
            last_auto: Instant::now(),
            pal: Pal::oxide(true),
            update: Update::default(),
            last_view: None,
            epoch: 0,
        };
        a.refresh_theme();
        if a.store.s.watch_bridge {
            platform::watch_bridge(true);
        }
        // no network at all when the data is fresh: opening the app often costs nothing
        if !a.store.s.feed_url.is_empty() && sync::local_now() - a.store.s.last_sync > 15 * 60 {
            a.sync();
        }
        a.check_update();
        a
    }

    fn say(&mut self, t: impl Into<String>) {
        self.toast = Some((t.into(), Instant::now()));
    }

    // ------------------------------------------------------------------ platform, theme, background work

    fn refresh_theme(&mut self) {
        let dark = match self.store.s.theme.as_str() {
            "light" => false,
            "dark" => true,
            _ => platform::dark().unwrap_or(true),
        };
        let pal = if self.store.s.theme == "light" || self.store.s.theme == "dark" {
            Pal::oxide(dark)
        } else {
            Pal::material(dark, &platform::system_colors()).unwrap_or_else(|| Pal::oxide(dark))
        };
        if pal != self.pal || self.last_theme.elapsed() > Duration::from_secs(3600) {
            platform::light_bars(!pal.dark);
        }
        self.pal = pal;
        apply(&self.ctx, pal);
        self.last_theme = Instant::now();
    }

    fn refresh_platform(&mut self) {
        if self.last_platform.elapsed() > Duration::from_millis(300) {
            let ppp = self.ctx.pixels_per_point().max(0.5);
            let i = platform::insets();
            self.insets = [i[0] as f32 / ppp, i[1] as f32 / ppp, i[2] as f32 / ppp, i[3] as f32 / ppp, i[4] as f32 / ppp];
            self.last_platform = Instant::now();
            // back from the school login: read the absent teachers right away
            let now_in = sync::logged_in(&self.dir);
            if now_in && !self.campus && !self.store.s.feed_url.is_empty() {
                self.sync();
            }
            self.campus = now_in;
        }
        if self.last_theme.elapsed() > Duration::from_secs(2) {
            self.refresh_theme();
        }
        // keep the watch's copy fresh while the app is open
        if self.syncing.is_none() && !self.store.s.feed_url.is_empty() && self.last_auto.elapsed() > Duration::from_secs(30 * 60) {
            self.sync();
        }
    }

    fn sync(&mut self) {
        if self.syncing.is_some() {
            return;
        }
        let (tx, rx) = channel();
        let (feed, abs, path, ctx) = (self.store.s.feed_url.clone(), self.store.s.absence_url.clone(), self.store.snapshot_path(), self.ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(sync::run(&feed, &abs, &path));
            ctx.request_repaint();
        });
        self.syncing = Some(rx);
        self.last_auto = Instant::now();
    }

    fn check_update(&mut self) {
        let (tx, rx) = channel();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let r = match platform::http_get(RELEASES) {
                Some(feed) => Ok((
                    update::newest_from_atom(&feed, SOURCE, "phone-v", "smplanner-phone").filter(|(v, _)| update::semver(v) > update::semver(VERSION)),
                    update::newest_from_atom(&feed, SOURCE, "watch-v", "smplanner-watch"),
                )),
                None => Err("Could not reach GitHub. Check the connection and try again.".to_string()),
            };
            let _ = tx.send(r);
            ctx.request_repaint();
        });
        self.update.rx = Some(rx);
        self.update.error = None;
    }

    fn poll(&mut self) {
        if let Some(rx) = &self.syncing {
            if let Ok(r) = rx.try_recv() {
                self.syncing = None;
                match r {
                    Ok(snap) => {
                        self.store.s.last_sync = snap.generated;
                        self.store.save();
                        self.snap = snap;
                        self.sync_error = None;
                        if self.go_planner {
                            self.go_planner = false;
                            self.tab = 0;
                        }
                        let first = !self.campus;
                        self.say(if first { "Schedule imported. Now log in with Smartschool to see absent teachers" } else { "Schedule updated" });
                    }
                    Err(e) => self.sync_error = Some(e),
                }
            }
        }
        if let Some(rx) = &self.update.rx {
            if let Ok(r) = rx.try_recv() {
                self.update.rx = None;
                self.update.checked = true;
                match r {
                    Ok((latest, watch)) => {
                        self.update.latest = latest;
                        // the newest watch app is kept here, for the watch to fetch over Bluetooth
                        if let Some((v, url)) = watch {
                            platform::watch_apk_fetch(&v, &url);
                        }
                    }
                    Err(e) => self.update.error = Some(e),
                }
            }
        }
        if self.toast.as_ref().is_some_and(|(_, t)| t.elapsed() > Duration::from_secs(3)) {
            self.toast = None;
        }
    }

    // ------------------------------------------------------------------ frame

    pub fn frame(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        if self.last_view != Some(self.tab) {
            self.last_view = Some(self.tab);
            self.epoch += 1;
        }
        ui::begin_frame(&ctx, self.epoch);
        self.refresh_platform();
        self.poll();
        let p = pal();
        let full = ui.max_rect();
        ui.painter().rect_filled(full, 0.0, p.bg);
        if ui.input(|i| i.key_pressed(egui::Key::BrowserBack) || i.key_pressed(egui::Key::Escape)) && self.tab != 0 && !self.store.s.feed_url.is_empty() {
            self.tab = 0;
        }
        let [top, bottom, left, right, kb] = self.insets;
        let nav_h = 76.0 + bottom;
        let bottom_space = if kb > 0.0 { kb } else { nav_h };
        let inner = Rect::from_min_max(
            Pos2::new(full.left() + left + 16.0, full.top() + top + 4.0),
            Pos2::new(full.right() - right - 16.0, full.bottom() - bottom_space),
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| match self.tab {
            0 => self.planner(ui),
            1 => self.absent(ui),
            _ => self.settings(ui),
        });
        if kb <= 0.0 {
            let items = [(ic::CLIPBOARD, "Planner"), (ic::WARNING, "Absent"), (ic::GEAR, "Settings")];
            if let Some(n) = ui::nav_bar(ui, &items, self.tab, bottom) {
                self.tab = n;
            }
        }
        if let Some((t, _)) = &self.toast {
            ui::snackbar(&ctx, t, bottom_space + 8.0);
            ctx.request_repaint_after(Duration::from_millis(500));
        }
        if self.syncing.is_some() || self.update.rx.is_some() {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
        // the countdown and the current lesson move on by themselves: once a minute, only while the app is on screen
        ctx.request_repaint_after(Duration::from_secs(60));
    }

    // ------------------------------------------------------------------ planner

    fn lesson_row(&self, ui: &mut Ui, l: &Lesson, now: i64) {
        let p = pal();
        let live = l.start <= now && now < l.end && !l.cancelled;
        let done = l.end <= now;
        let ink = if l.cancelled || done { p.muted } else { p.text };
        ui.horizontal(|ui| {
            ui.set_min_height(56.0);
            ui.vertical(|ui| {
                ui.set_width(52.0);
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.add_space(6.0);
                ui.label(RichText::new(time::hhmm(l.start)).font(medium(15.0)).monospace().color(if live { p.accent } else { ink }));
                ui.label(RichText::new(time::hhmm(l.end)).size(12.5).monospace().color(p.muted));
            });
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.add_space(6.0);
                let mut t = RichText::new(&l.title).font(medium(16.0)).color(ink);
                if l.cancelled {
                    t = t.strikethrough();
                }
                ui.label(t);
                let mut sub = l.location.clone();
                if !l.teacher.is_empty() {
                    if !sub.is_empty() {
                        sub.push_str(" · ");
                    }
                    sub.push_str(&l.teacher);
                }
                if !sub.is_empty() {
                    ui.label(RichText::new(sub).size(13.5).color(p.muted));
                }
                if !l.note.is_empty() {
                    ui.label(RichText::new(&l.note).size(12.5).color(p.muted));
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if l.cancelled {
                    ui::chip(ui, None, "Cancelled", false);
                } else if l.absent {
                    ui::chip(ui, Some(ic::WARNING), "Absent", true);
                } else if live {
                    ui::chip(ui, None, "Now", true);
                }
            });
        });
    }

    fn hero(&self, ui: &mut Ui, now: i64) {
        let p = pal();
        let cur = plan::current(&self.snap.lessons, now);
        let nxt = plan::next(&self.snap.lessons, now);
        let (label, l) = match (cur, nxt) {
            (Some(c), _) => ("Now", Some(c)),
            (None, n) => ("Next lesson", n),
        };
        egui::Frame::new().fill(p.container).corner_radius(r(32)).inner_margin(egui::Margin::same(22)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(RichText::new(label.to_uppercase()).size(12.5).font(medium(12.5)).color(p.on_container.gamma_multiply(0.75)));
            match l {
                Some(l) => {
                    ui.label(RichText::new(&l.title).font(semibold(30.0)).color(p.on_container));
                    let when = if cur.is_some() {
                        format!("until {}", time::hhmm(l.end))
                    } else {
                        let m = (l.start - now + 59) / 60;
                        let day = (time::day_start(l.start) - time::day_start(now)) / 86400;
                        match day {
                            0 => format!("{} · {}", time::hhmm(l.start), mins_text(m)),
                            1 => format!("Tomorrow {}", time::hhmm(l.start)),
                            _ => format!("{} {}", time::DAYS[time::weekday(l.start)], time::hhmm(l.start)),
                        }
                    };
                    ui.label(RichText::new(when).font(medium(17.0)).color(p.on_container));
                    let mut sub = l.location.clone();
                    if !l.teacher.is_empty() {
                        sub = if sub.is_empty() { l.teacher.clone() } else { format!("{sub} · {}", l.teacher) };
                    }
                    if !sub.is_empty() {
                        ui.label(RichText::new(sub).size(14.5).color(p.on_container.gamma_multiply(0.8)));
                    }
                    if l.absent {
                        ui.add_space(8.0);
                        ui::chip(ui, Some(ic::WARNING), "Teacher absent", true);
                    }
                }
                None => {
                    ui.label(RichText::new("No more lessons").font(semibold(26.0)).color(p.on_container));
                    ui.label(RichText::new("Enjoy the free time").size(15.0).color(p.on_container.gamma_multiply(0.8)));
                }
            }
        });
    }

    /// Who is absent today, right under the next lesson: the thing you look for first.
    fn absent_banner(&mut self, ui: &mut Ui, now: i64) {
        let p = pal();
        let today = absence::on_day(&self.snap.absences, now);
        let mut login = false;
        egui::Frame::new().fill(if today.is_empty() { p.card } else { mix(p.card, p.bad, 0.16) }).corner_radius(r(24)).inner_margin(egui::Margin::same(16)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 3.0;
            ui.horizontal(|ui| {
                let (glyph, color) = if today.is_empty() { (ic::CHECK, p.good) } else { (ic::WARNING, p.bad) };
                ui::icon(ui, glyph, 22.0, color);
                let title = if !today.is_empty() {
                    format!("{} absent today", today.len())
                } else if self.snap.absences_known {
                    "No teachers absent today".to_string()
                } else {
                    "Absent teachers".to_string()
                };
                ui.label(RichText::new(title).font(medium(16.0)).color(p.text));
            });
            for a in &today {
                let when = if a.periods.is_empty() { "all day".to_string() } else { smplanner_core::absence::periods_note(&a.periods) };
                ui.label(RichText::new(format!("{}  ·  {when}", a.teacher)).size(14.5).color(p.text));
            }
            if !self.snap.absences_known && !self.campus {
                ui.label(RichText::new("Log in with Smartschool to see who is absent.").size(14.0).color(p.muted));
                ui.add_space(4.0);
                if tap(&ui::button(ui, Kind::Filled, Some(ic::LOCK), "Log in", 0.0)) {
                    login = true;
                }
            }
            if !self.snap.notice.is_empty() {
                ui.label(RichText::new(&self.snap.notice).size(13.5).color(p.bad));
                ui.add_space(4.0);
                if tap(&ui::button(ui, Kind::Tonal, Some(ic::LOCK), "Log in again", 0.0)) {
                    login = true;
                }
            }
        });
        if login {
            platform::campus_login();
        }
    }

    fn planner(&mut self, ui: &mut Ui) {
        let p = pal();
        let now = sync::local_now();
        let mut do_sync = false;
        ui::top_bar(ui, false, "Planner", None, |ui| {
            if self.syncing.is_some() {
                ui::spinner(ui, 22.0);
            } else if tap(&ui::icon_button(ui, ic::REFRESH, p.text, None)) {
                do_sync = true;
            }
        });
        if do_sync {
            self.sync();
        }
        ui.add_space(8.0);
        if self.snap.lessons.is_empty() {
            if let Some(e) = &self.sync_error {
                ui::card(ui, |ui| ui.label(RichText::new(e).size(14.5).color(p.bad)));
                ui.add_space(10.0);
            }
            self.absent_banner(ui, now);
            ui::empty_state(ui, ic::CLIPBOARD, "No schedule yet", "Paste your calendar link in Settings.", p.accent);
            return;
        }
        let mut range = self.range;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            if let Some(e) = &self.sync_error {
                ui::card(ui, |ui| ui.label(RichText::new(e).size(14.5).color(p.bad)));
                ui.add_space(10.0);
            }
            self.hero(ui, now);
            ui.add_space(10.0);
            self.absent_banner(ui, now);
            ui.add_space(14.0);
            ui::segmented(ui, &[(ic::CHECK, "Today"), (ic::GRID, "Week")], &mut range);
            ui.add_space(6.0);
            let today = time::day_start(now);
            let first = if range == 0 { today } else { today - time::weekday(now) as i64 * 86400 };
            let days = if range == 0 { 1 } else { 7 };
            for d in 0..days {
                let day = first + d * 86400;
                let ls = plan::day(&self.snap.lessons, day);
                if range == 1 && time::weekday(day) >= 5 && ls.is_empty() {
                    continue;
                }
                let (_, m, dd) = time::civil_from_days(day / 86400);
                ui::section(ui, &format!("{} {dd}/{m}", time::DAYS[time::weekday(day)]));
                if ls.is_empty() {
                    ui::card(ui, |ui| ui.label(RichText::new("No lessons").size(14.5).color(p.muted)));
                } else {
                    ui::card(ui, |ui| {
                        for (i, l) in ls.iter().enumerate() {
                            if i > 0 {
                                ui.separator();
                            }
                            self.lesson_row(ui, l, now);
                        }
                    });
                }
            }
            ui.add_space(16.0);
        });
        self.range = range;
    }

    // ------------------------------------------------------------------ absent teachers

    fn absent(&mut self, ui: &mut Ui) {
        let p = pal();
        let now = sync::local_now();
        let mut login = false;
        ui::top_bar(ui, false, "Absent teachers", None, |_| {});
        ui.add_space(8.0);
        let list = absence::upcoming(&self.snap.absences, now, 14);
        if !self.snap.notice.is_empty() {
            ui::card(ui, |ui| {
                ui.label(RichText::new(&self.snap.notice).size(14.5).color(p.bad));
                ui.add_space(6.0);
                if tap(&ui::button(ui, Kind::Tonal, Some(ic::LOCK), "Log in again", 0.0)) {
                    login = true;
                }
            });
            ui.add_space(8.0);
        }
        if list.is_empty() {
            if self.snap.absences_known {
                ui::empty_state(ui, ic::CHECK, "All teachers present", "Nobody is absent this week.", p.good);
            } else {
                ui::empty_state(ui, ic::LOCK, "Log in to see absences", "Log in with your Smartschool account. The password stays in Smartschool's own login page.", p.accent);
                ui.vertical_centered(|ui| {
                    if tap(&ui::button(ui, Kind::Filled, Some(ic::LOCK), "Log in", 0.0)) {
                        login = true;
                    }
                });
            }
        } else {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                let mut last_day = -1;
                for a in &list {
                    let day = time::day_start(a.start.max(time::day_start(now)));
                    if day != last_day {
                        last_day = day;
                        let (_, m, d) = time::civil_from_days(day / 86400);
                        let name = if day == time::day_start(now) { "Today".to_string() } else { format!("{} {d}/{m}", time::DAYS[time::weekday(day)]) };
                        ui::section(ui, &name);
                    }
                    ui::card(ui, |ui| {
                        let sub = if a.periods.is_empty() { "All day".to_string() } else { smplanner_core::absence::periods_note(&a.periods) };
                        ui::row(ui, ic::WARNING, &a.teacher, &sub, |_| {});
                    });
                    ui.add_space(8.0);
                }
            });
        }
        if login {
            platform::campus_login();
        }
    }

    // ------------------------------------------------------------------ settings

    fn settings(&mut self, ui: &mut Ui) {
        let p = pal();
        let first = self.store.s.feed_url.is_empty();
        ui::top_bar(ui, false, if first { "Welcome" } else { "Settings" }, None, |_| {});
        ui.add_space(8.0);
        let mut import = false;
        let mut check = false;
        let mut logout = false;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui::section(ui, "Schedule");
            ui::card(ui, |ui| {
                ui.label(RichText::new("Paste the ICS export link (calendar feed) of your schedule.").size(14.5).color(p.muted));
                ui.add_space(8.0);
                let w = ui.available_width();
                ui::field(ui, &mut self.feed_in, "https:// or webcal:// link", w);
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if tap(&ui::button(ui, Kind::Tonal, Some(ic::CLIPBOARD), "Paste", 0.0)) {
                        self.feed_in = platform::clipboard().trim().to_string();
                    }
                    if self.syncing.is_some() {
                        ui::spinner(ui, 22.0);
                    } else if tap(&ui::button(ui, Kind::Filled, Some(ic::DOWNLOAD), "Import", 0.0)) {
                        import = true;
                    }
                });
                if let Some(e) = &self.sync_error {
                    ui.add_space(8.0);
                    ui.label(RichText::new(e).size(14.0).color(p.bad));
                } else if self.store.s.last_sync > 0 {
                    ui.add_space(8.0);
                    ui.label(RichText::new(format!("{} lessons imported", self.snap.lessons.len())).size(14.0).color(p.muted));
                }
            });
            ui::section(ui, "Absent teachers: Smartschool login");
            ui::card(ui, |ui| {
                let sub = if self.campus { "Logged in" } else { "Log in with Smartschool to see who is absent" };
                ui::row(ui, ic::LOCK, "School login", sub, |ui| {
                    if self.campus {
                        if tap(&ui::button(ui, Kind::Tonal, None, "Log out", 0.0)) {
                            logout = true;
                        }
                    } else if tap(&ui::button(ui, Kind::Filled, None, "Log in", 0.0)) {
                        platform::campus_login();
                    }
                });
            });
            ui::section(ui, "Absence feed (optional)");
            ui::card(ui, |ui| {
                ui.label(RichText::new("A second feed with one event per absence, such as \"J. Peeters afwezig\". Lessons that say a teacher is absent are picked up from the schedule on their own.").size(14.0).color(p.muted));
                ui.add_space(8.0);
                let w = ui.available_width();
                ui::field(ui, &mut self.abs_in, "Absence feed link", w);
            });
            ui::section(ui, "Watch");
            ui::card(ui, |ui| {
                let mut on = usize::from(self.store.s.watch_bridge);
                ui.label(RichText::new("Your watch gets the planner from this phone over Bluetooth, so it never needs Wi-Fi.").size(14.0).color(p.muted));
                ui.add_space(8.0);
                if ui::segmented(ui, &[(ic::CLOSE, "Off"), (ic::WATCH, "On")], &mut on) {
                    self.store.s.watch_bridge = on == 1;
                    platform::watch_bridge(on == 1);
                    self.store.save();
                }
                if self.store.s.watch_bridge {
                    ui.add_space(6.0);
                    let msg = match platform::watch_bridge_state() {
                        2 => "Allow Bluetooth for Smart Planner when Android asks.",
                        3 => "This phone has no Bluetooth.",
                        _ => "Ready. Open Smart Planner on the watch.",
                    };
                    ui.label(RichText::new(msg).size(14.0).color(p.muted));
                }
            });
            ui::section(ui, "Appearance");
            ui::card(ui, |ui| {
                let mut sel = match self.store.s.theme.as_str() {
                    "light" => 1,
                    "dark" => 2,
                    _ => 0,
                };
                if ui::segmented(ui, &[(ic::SPARKLE, "Auto"), (ic::SPEAKER, "Light"), (ic::MOON, "Dark")], &mut sel) {
                    self.store.s.theme = ["auto", "light", "dark"][sel].into();
                    self.store.save();
                    self.refresh_theme();
                }
            });
            ui::section(ui, "Updates");
            ui::card(ui, |ui| {
                let (state, prog) = platform::update_status();
                let checking = self.update.rx.is_some();
                let sub = if checking {
                    "Checking…".to_string()
                } else if let Some((v, _)) = &self.update.latest {
                    match state {
                        1 => format!("Downloading {v}… {prog}%"),
                        2 => "Confirm the update on the next screen".into(),
                        3 => {
                            // the installer's own text is long and would run under the button: a short, readable one
                            let e = platform::update_error();
                            if e.contains("INCONSISTENT") || e.contains("INCOMPATIBLE") || e.contains("signatures") {
                                "Different signing key: uninstall once, then install from GitHub".to_string()
                            } else {
                                e.chars().take(60).collect()
                            }
                        }
                        4 => "Installed. The app restarts".into(),
                        _ => format!("Version {v} is available"),
                    }
                } else if let Some(e) = &self.update.error {
                    e.clone()
                } else if self.update.checked {
                    "You have the newest version".into()
                } else {
                    String::new()
                };
                let latest = self.update.latest.clone();
                ui::row(ui, ic::UPDATE, &format!("Smart Planner {VERSION}"), &sub, |ui| {
                    if checking || state == 1 {
                        ui::spinner(ui, 22.0);
                    } else if let Some((_, url)) = &latest {
                        if tap(&ui::button(ui, Kind::Filled, None, "Update", 0.0)) {
                            platform::install_update(url);
                        }
                    } else if tap(&ui::button(ui, Kind::Tonal, None, "Check", 0.0)) {
                        check = true;
                    }
                });
                if state == 1 || state == 2 {
                    ui.ctx().request_repaint_after(Duration::from_millis(250));
                }
            });
            ui::section(ui, "Watch app");
            ui::card(ui, |ui| {
                let (st, prog) = platform::watch_apk_status();
                let have = platform::watch_apk_version();
                let sub = match st {
                    1 => format!("Downloading… {prog}%"),
                    3 => platform::watch_apk_error(),
                    _ if !have.is_empty() => format!("Version {have} is ready. Open Smart Planner on the watch: Settings > Update from phone"),
                    _ => "Tap Check to get the newest watch app".to_string(),
                };
                ui::row(ui, ic::WATCH, "Update the watch from here", &sub, |ui| {
                    if st == 1 {
                        ui::spinner(ui, 22.0);
                    } else if tap(&ui::button(ui, Kind::Tonal, None, "Check", 0.0)) {
                        check = true;
                    }
                });
                if st == 1 {
                    ui.ctx().request_repaint_after(Duration::from_millis(250));
                }
            });
            ui::section(ui, "About");
            ui::card(ui, |ui| {
                ui::row(ui, ic::INFO, "Source code", SOURCE, |ui| {
                    if tap(&ui::icon_button(ui, ic::OPEN, p.text, None)) {
                        platform::open_url(SOURCE);
                    }
                });
            });
            ui.add_space(16.0);
        });
        if logout {
            sync::log_out(&self.dir);
            self.campus = false;
            self.say("Logged out");
        }
        if check {
            self.check_update();
        }
        if import {
            let feed = self.feed_in.trim().to_string();
            if feed.is_empty() {
                self.say("Paste a link first");
            } else {
                self.store.s.feed_url = feed;
                self.store.s.absence_url = self.abs_in.trim().to_string();
                self.store.save();
                self.go_planner = true;
                self.sync();
            }
        }
        // keep the optional absence link, even when nothing is imported right now
        if self.store.s.absence_url != self.abs_in.trim() && !self.abs_in.is_empty() && !first {
            self.store.s.absence_url = self.abs_in.trim().to_string();
            self.store.save();
        }
    }
}
