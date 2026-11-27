//! The watch app: one scrolling list on the round screen. The next lesson first, then today, then absent teachers,
//! then refresh and update. The phone does the fetching; the watch only shows it.
use std::{
    path::PathBuf,
    sync::mpsc::{channel, Receiver},
    time::{Duration, Instant},
};

use egui::{Color32, FontId, Ui};
use smplanner_core::{absence, plan, time, update, Snapshot};

use crate::{
    input, link, platform,
    round::{self, Cell, Geo, Scroller},
    theme::*,
    ui::ic,
};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const SOURCE: &str = "https://github.com/veelvoer/smplanner";
const RELEASES: &str = "https://github.com/veelvoer/smplanner/releases.atom";

#[derive(Clone, Copy, PartialEq)]
enum Act {
    None,
    Refresh,
    CheckUpdate,
    InstallUpdate,
}

pub struct App {
    dir: PathBuf,
    snap: Snapshot,
    ctx: egui::Context,
    scroll: Scroller,
    pal: Option<Pal>,
    fetching: Option<Receiver<Result<(), String>>>,
    status: String,
    checking: Option<Receiver<Option<(String, String)>>>,
    latest: Option<(String, String)>,
    update_note: String,
}

fn load(dir: &std::path::Path) -> Snapshot {
    std::fs::read_to_string(dir.join("snapshot.json")).map(|t| Snapshot::from_json(&t)).unwrap_or_default()
}

fn local_now() -> i64 {
    let utc = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    utc + platform::tz_offset(utc)
}

impl App {
    pub fn new(ctx: &egui::Context, dir: PathBuf) -> Self {
        fonts(ctx);
        let c = ctx.clone();
        input::set_repaint(move || c.request_repaint());
        let mut a = Self {
            snap: load(&dir),
            dir,
            ctx: ctx.clone(),
            scroll: Scroller::default(),
            pal: None,
            fetching: None,
            status: String::new(),
            checking: None,
            latest: None,
            update_note: String::new(),
        };
        a.fetch_if_stale();
        a
    }

    /// Bluetooth is only used when the copy is old: a fresh one costs nothing.
    fn fetch_if_stale(&mut self) {
        if local_now() - self.snap.generated > 10 * 60 {
            self.fetch();
        }
    }

    fn fetch(&mut self) {
        if self.fetching.is_some() {
            return;
        }
        let (tx, rx) = channel();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(link::fetch());
            ctx.request_repaint();
        });
        self.fetching = Some(rx);
        self.status = "Asking your phone…".into();
    }

    fn check_update(&mut self) {
        let (tx, rx) = channel();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let r = platform::http_get(RELEASES).and_then(|f| update::newest_from_atom(&f, SOURCE, "watch-v", "smplanner-watch"));
            let r = r.filter(|(v, _)| update::semver(v) > update::semver(VERSION));
            let _ = tx.send(r);
            ctx.request_repaint();
        });
        self.checking = Some(rx);
        self.update_note = "Checking…".into();
    }

    fn theme(&mut self) {
        let mut p = Pal::material(true, &platform::system_colors()).unwrap_or_else(|| Pal::oxide(true));
        // a watch screen is OLED: real black saves battery and looks deeper
        p.bg = Color32::BLACK;
        p.deep = Color32::BLACK;
        p.card = mix(Color32::BLACK, p.card, 0.8);
        if self.pal != Some(p) {
            self.pal = Some(p);
            apply(&self.ctx, p);
            self.ctx.all_styles_mut(|s| {
                s.spacing.item_spacing = egui::vec2(6.0, 6.0);
                s.text_styles.insert(egui::TextStyle::Body, FontId::proportional(13.0));
                s.text_styles.insert(egui::TextStyle::Button, medium(13.0));
                s.text_styles.insert(egui::TextStyle::Heading, semibold(16.0));
            });
        }
    }

    fn poll(&mut self) {
        if let Some(rx) = &self.fetching {
            if let Ok(r) = rx.try_recv() {
                self.fetching = None;
                match r {
                    Ok(()) => {
                        self.snap = load(&self.dir);
                        self.status = if self.snap.lessons.is_empty() { "Nothing imported on the phone yet".into() } else { String::new() };
                    }
                    Err(e) => self.status = e,
                }
            }
        }
        if let Some(rx) = &self.checking {
            if let Ok(r) = rx.try_recv() {
                self.checking = None;
                self.update_note = if r.is_some() { String::new() } else { format!("Version {VERSION} is the newest") };
                self.latest = r;
            }
        }
    }

    fn cells(&self, now: i64) -> (Vec<Cell>, Vec<Act>) {
        let mut cells: Vec<Cell> = Vec::new();
        let mut acts: Vec<Act> = Vec::new();
        let mut push = |c: Cell, a: Act, cells: &mut Vec<Cell>, acts: &mut Vec<Act>| {
            cells.push(c);
            acts.push(a);
        };
        let lessons = &self.snap.lessons;
        push(Cell::Title(if plan::current(lessons, now).is_some() { "Now".into() } else { "Next lesson".into() }), Act::None, &mut cells, &mut acts);
        match plan::current(lessons, now).or_else(|| plan::next(lessons, now)) {
            Some(l) => {
                let sub = if l.start <= now { format!("until {}", time::hhmm(l.end)) } else { plan::headline(l, now).replacen(&l.title, "", 1).trim().to_string() };
                let sub = if l.location.is_empty() { sub } else { format!("{sub} · {}", l.location) };
                let icon = if l.absent { ic::WARNING } else { ic::CLIPBOARD };
                push(Cell::Row { icon, title: l.title.clone(), sub, caret: false }, Act::None, &mut cells, &mut acts);
                if l.absent {
                    push(Cell::Note(format!("{} is absent", if l.teacher.is_empty() { "The teacher".into() } else { l.teacher.clone() })), Act::None, &mut cells, &mut acts);
                }
            }
            None => push(Cell::Note("No more lessons".into()), Act::None, &mut cells, &mut acts),
        }
        // absent teachers come second: that is what you look for
        let gone = absence::on_day(&self.snap.absences, now);
        push(Cell::Title(if gone.is_empty() { "Absent today".into() } else { format!("{} absent today", gone.len()) }), Act::None, &mut cells, &mut acts);
        if gone.is_empty() {
            let note = if self.snap.absences_known { "Everyone is present" } else { "Log in on the phone to see absences" };
            push(Cell::Note(note.into()), Act::None, &mut cells, &mut acts);
        }
        for a in gone {
            let sub = if a.periods.is_empty() { "all day".to_string() } else { smplanner_core::absence::periods_note(&a.periods) };
            push(Cell::Row { icon: ic::WARNING, title: a.teacher.clone(), sub, caret: false }, Act::None, &mut cells, &mut acts);
        }
        push(Cell::Title("Today".into()), Act::None, &mut cells, &mut acts);
        let today = plan::day(lessons, now);
        if today.is_empty() {
            push(Cell::Note("No lessons today".into()), Act::None, &mut cells, &mut acts);
        }
        for l in today {
            let mut sub = format!("{}–{}", time::hhmm(l.start), time::hhmm(l.end));
            if !l.location.is_empty() {
                sub = format!("{sub} · {}", l.location);
            }
            if l.cancelled {
                sub = format!("{sub} · cancelled");
            } else if l.absent {
                sub = format!("{sub} · absent");
            }
            let icon = if l.absent { ic::WARNING } else if l.end <= now { ic::CHECK } else { ic::CLIPBOARD };
            push(Cell::Row { icon, title: l.title.clone(), sub, caret: false }, Act::None, &mut cells, &mut acts);
        }
        let later: Vec<_> = absence::upcoming(&self.snap.absences, now, 7).into_iter().filter(|a| a.start >= time::day_start(now) + 86400).collect();
        if !later.is_empty() {
            push(Cell::Title("Absent later".into()), Act::None, &mut cells, &mut acts);
        }
        for a in later {
            let day = time::day_start(a.start);
            push(Cell::Row { icon: ic::WARNING, title: a.teacher.clone(), sub: time::DAYS_SHORT[time::weekday(day)].to_string(), caret: false }, Act::None, &mut cells, &mut acts);
        }
        if !self.snap.notice.is_empty() {
            push(Cell::Note(self.snap.notice.clone()), Act::None, &mut cells, &mut acts);
        }
        push(Cell::Spacer(6.0), Act::None, &mut cells, &mut acts);
        let busy = self.fetching.is_some();
        push(Cell::Button { icon: Some(ic::REFRESH), text: if busy { "Syncing…".into() } else { "Refresh".into() }, filled: true }, Act::Refresh, &mut cells, &mut acts);
        if !self.status.is_empty() {
            push(Cell::Note(self.status.clone()), Act::None, &mut cells, &mut acts);
        } else if self.snap.generated > 0 {
            push(Cell::Note(format!("Phone data from {}", time::hhmm(self.snap.generated))), Act::None, &mut cells, &mut acts);
        }
        let (state, prog) = platform::update_status();
        if let Some((v, _)) = &self.latest {
            let text = match state {
                1 => format!("Downloading… {prog}%"),
                2 => "Confirm on the watch".into(),
                3 => "Update failed".into(),
                _ => format!("Update to {v}"),
            };
            push(Cell::Button { icon: Some(ic::UPDATE), text, filled: false }, Act::InstallUpdate, &mut cells, &mut acts);
        } else {
            push(Cell::Button { icon: Some(ic::UPDATE), text: "Check for update".into(), filled: false }, Act::CheckUpdate, &mut cells, &mut acts);
            if !self.update_note.is_empty() {
                push(Cell::Note(self.update_note.clone()), Act::None, &mut cells, &mut acts);
            }
        }
        push(Cell::Note(format!("Smart Planner {VERSION}")), Act::None, &mut cells, &mut acts);
        (cells, acts)
    }

    pub fn frame(&mut self, ui: &mut Ui) {
        self.theme();
        self.poll();
        let full = ui.max_rect();
        ui.painter().rect_filled(full, 0.0, Color32::BLACK);
        let turn = input::take_rotary();
        self.scroll.nudge(turn);
        if input::take_reopened() {
            self.scroll.reset();
            self.fetch_if_stale();
        }
        if input::take_back() {
            if self.scroll.off > 1.0 {
                self.scroll.reset();
            } else {
                link::finish();
            }
        }
        let now = local_now();
        let (cells, acts) = self.cells(now);
        let geo = Geo::new(full);
        if let Some(hit) = round::list(ui, geo, full, &mut self.scroll, &cells) {
            match acts.get(hit.index).copied().unwrap_or(Act::None) {
                Act::Refresh => self.fetch(),
                Act::CheckUpdate => self.check_update(),
                Act::InstallUpdate => {
                    if let Some((_, url)) = &self.latest {
                        platform::install_update(url);
                    }
                }
                Act::None => {}
            }
        }
        // the clock-dependent rows move on by themselves
        ui.ctx().request_repaint_after(Duration::from_secs(60));
        if self.fetching.is_some() || self.checking.is_some() || matches!(platform::update_status().0, 1 | 2) {
            ui.ctx().request_repaint_after(Duration::from_millis(250));
        }
    }
}
