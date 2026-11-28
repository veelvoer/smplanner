//! The watch's screens, built here in Rust and drawn by the watch's native Android views (smooth scrolling, the bezel,
//! almost no battery). A screen is JSON: a title, an optional hero card and a list of items; items can lead to another
//! screen ("go"). The Java side knows nothing about lessons.
use serde_json::{json, Value};

use crate::{
    absence::{on_day, periods_note},
    model::{Lesson, Snapshot},
    plan,
    time::{civil_from_days, day_start, hhmm, weekday, DAYS, DAYS_SHORT},
};

fn day_name(day: i64, now: i64) -> String {
    let diff = (day_start(day) - day_start(now)) / 86400;
    let (_, m, d) = civil_from_days(day.div_euclid(86400));
    match diff {
        0 => "Today".into(),
        1 => "Tomorrow".into(),
        _ => format!("{} {d}/{m}", DAYS_SHORT[weekday(day)]),
    }
}

fn in_text(mins: i64) -> String {
    match mins {
        m if m < 1 => "now".into(),
        m if m < 60 => format!("in {m} min"),
        m if m < 24 * 60 => format!("in {} h {} min", m / 60, m % 60),
        m => format!("in {} days", m / (24 * 60)),
    }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn lesson_row(snap: &Snapshot, i: usize, now: i64) -> Value {
    let l = &snap.lessons[i];
    let mut sub = format!("{}–{}", hhmm(l.start), hhmm(l.end));
    if !l.location.is_empty() {
        sub = format!("{sub} · {}", l.location);
    }
    let live = l.start <= now && now < l.end && !l.cancelled;
    let (chip, tone) = if l.cancelled {
        ("cancelled", "muted")
    } else if l.absent {
        ("absent", "bad")
    } else if live {
        ("now", "accent")
    } else {
        ("", if l.end <= now { "muted" } else { "normal" })
    };
    json!({"kind": "row", "title": l.title, "sub": sub, "chip": chip, "tone": tone, "go": {"page": "detail", "id": i}})
}

fn hero(snap: &Snapshot, i: usize, now: i64, live: bool) -> Value {
    let l = &snap.lessons[i];
    let mut sub = if live { format!("until {}", hhmm(l.end)) } else { in_text((l.start - now + 59) / 60) };
    if (day_start(l.start) - day_start(now)) / 86400 >= 1 {
        sub = day_name(l.start, now);
    }
    if !l.location.is_empty() {
        sub = format!("{sub} · {}", l.location);
    }
    // the ring around the card: how far the lesson is, or how close it is (the last hour before it starts)
    let progress = if live {
        ((now - l.start) as f64 / (l.end - l.start).max(1) as f64).clamp(0.0, 1.0)
    } else if day_start(l.start) == day_start(now) {
        1.0 - ((l.start - now) as f64 / 3600.0).clamp(0.0, 1.0)
    } else {
        0.0
    };
    json!({"label": if live { "NOW" } else { "NEXT LESSON" }, "title": l.title, "time": hhmm(l.start), "sub": sub, "progress": progress,
        "chip": if l.absent { "Teacher absent" } else { "" }, "tone": if l.absent { "bad" } else { "accent" }, "go": {"page": "detail", "id": i}})
}

fn index_of(snap: &Snapshot, l: &Lesson) -> usize {
    snap.lessons.iter().position(|x| std::ptr::eq(x, l)).unwrap_or(0)
}

/// `page`: home, day (`day`: offset from today), week, absent, detail (`id`: lesson index).
pub fn screen(snap: &Snapshot, now: i64, page: &str, day: i64, id: usize) -> Value {
    let lessons = &snap.lessons;
    match page {
        "day" => {
            let d = day_start(now) + day * 86400;
            let idx: Vec<usize> = (0..lessons.len()).filter(|&i| lessons[i].start >= d && lessons[i].start < d + 86400).collect();
            let items: Vec<Value> = if idx.is_empty() { vec![json!({"kind": "note", "title": "No lessons"})] } else { idx.iter().map(|&i| lesson_row(snap, i, now)).collect() };
            json!({"title": day_name(d, now), "items": items})
        }
        "week" => {
            // Monday of this week; from Saturday on, next week
            let mut monday = day_start(now) - weekday(now) as i64 * 86400;
            if weekday(now) >= 5 {
                monday += 7 * 86400;
            }
            let items: Vec<Value> = (0..5)
                .map(|k| {
                    let d = monday + k * 86400;
                    let n = plan::day(lessons, d).iter().filter(|l| !l.cancelled).count();
                    let gone = on_day(&snap.absences, d).len();
                    let (_, m, dd) = civil_from_days(d.div_euclid(86400));
                    let mut sub = if n == 0 { "No lessons".to_string() } else { plural(n, "lesson", "lessons") };
                    if gone > 0 {
                        sub = format!("{sub} · {gone} absent");
                    }
                    json!({"kind": "card", "title": format!("{} {dd}/{m}", DAYS[weekday(d)]), "sub": sub, "tone": if gone > 0 { "bad" } else { "normal" },
                        "go": {"page": "day", "day": (d - day_start(now)) / 86400}})
                })
                .collect();
            json!({"title": "Week", "items": items})
        }
        "absent" => {
            let mut items: Vec<Value> = Vec::new();
            let today = on_day(&snap.absences, now);
            items.push(json!({"kind": "section", "title": "Today"}));
            if today.is_empty() {
                let note = if snap.absences_known { "Everyone is present" } else { "Log in with Smartschool on the phone" };
                items.push(json!({"kind": "note", "title": note}));
            }
            for a in &today {
                let sub = if a.periods.is_empty() { "all day".to_string() } else { periods_note(&a.periods) };
                items.push(json!({"kind": "row", "title": a.teacher, "sub": sub, "tone": "bad"}));
            }
            let mut later: Vec<&crate::Absence> = snap.absences.iter().filter(|a| a.start >= day_start(now) + 86400 && a.start < day_start(now) + 8 * 86400).collect();
            later.sort_by(|a, b| a.start.cmp(&b.start).then(a.teacher.cmp(&b.teacher)));
            let mut last = -1;
            for a in later {
                if a.start != last {
                    last = a.start;
                    items.push(json!({"kind": "section", "title": day_name(a.start, now)}));
                }
                let sub = if a.periods.is_empty() { "all day".to_string() } else { periods_note(&a.periods) };
                items.push(json!({"kind": "row", "title": a.teacher, "sub": sub, "tone": "normal"}));
            }
            if !snap.notice.is_empty() {
                items.push(json!({"kind": "note", "title": snap.notice}));
            }
            json!({"title": "Absent", "items": items})
        }
        "detail" => {
            let Some(l) = lessons.get(id) else { return json!({"title": "Lesson", "items": [{"kind": "note", "title": "Not found"}]}) };
            let mut items: Vec<Value> = vec![json!({"kind": "row", "title": format!("{}–{}", hhmm(l.start), hhmm(l.end)), "sub": day_name(l.start, now), "tone": "normal"})];
            if !l.location.is_empty() {
                items.push(json!({"kind": "row", "title": l.location, "sub": "room", "tone": "normal"}));
            }
            if !l.teacher.is_empty() {
                items.push(json!({"kind": "row", "title": l.teacher, "sub": if l.absent { "absent" } else { "teacher" }, "tone": if l.absent { "bad" } else { "normal" }}));
            }
            if !l.note.is_empty() {
                items.push(json!({"kind": "note", "title": l.note}));
            }
            if l.cancelled {
                items.push(json!({"kind": "note", "title": "This lesson is cancelled"}));
            }
            json!({"title": l.title, "items": items})
        }
        _ => {
            let cur = plan::current(lessons, now).map(|l| index_of(snap, l));
            let nxt = plan::next(lessons, now).map(|l| index_of(snap, l));
            let hero_v = match (cur, nxt) {
                (Some(i), _) => Some(hero(snap, i, now, true)),
                (None, Some(i)) => Some(hero(snap, i, now, false)),
                _ => None,
            };
            let today = plan::day(lessons, now).iter().filter(|l| !l.cancelled).count();
            let left = plan::day(lessons, now).iter().filter(|l| !l.cancelled && l.end > now).count();
            let tomorrow = plan::day(lessons, now + 86400).iter().filter(|l| !l.cancelled).count();
            let gone = on_day(&snap.absences, now).len();
            let absent_sub = if gone > 0 {
                format!("{gone} today")
            } else if snap.absences_known {
                "None today".to_string()
            } else {
                "Log in on the phone".to_string()
            };
            let items = vec![
                json!({"kind": "card", "title": "Today", "sub": if today == 0 { "No lessons".to_string() } else { format!("{} · {left} to go", plural(today, "lesson", "lessons")) }, "icon": "today", "tone": "normal", "go": {"page": "day", "day": 0}}),
                json!({"kind": "card", "title": "Absent", "sub": absent_sub, "icon": "absent", "tone": if gone > 0 { "bad" } else { "normal" }, "go": {"page": "absent"}}),
                json!({"kind": "card", "title": "Tomorrow", "sub": if tomorrow == 0 { "No lessons".to_string() } else { plural(tomorrow, "lesson", "lessons") }, "icon": "tomorrow", "tone": "normal", "go": {"page": "day", "day": 1}}),
                json!({"kind": "card", "title": "Week", "sub": "Mon to Fri", "icon": "week", "tone": "normal", "go": {"page": "week"}}),
            ];
            let mut v = json!({"title": "Planner", "items": items, "synced": if snap.generated > 0 { hhmm(snap.generated) } else { String::new() }});
            if let Some(h) = hero_v {
                v["hero"] = h;
            } else {
                v["empty"] = json!(if lessons.is_empty() { "Nothing here yet. Import your schedule on the phone." } else { "No more lessons" });
            }
            v
        }
    }
}

pub fn screen_json(snapshot_json: &str, now: i64, page: &str, day: i64, id: usize) -> String {
    screen(&Snapshot::from_json(snapshot_json), now, page, day, id).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Absence;

    fn snap() -> Snapshot {
        let mk = |s, e, t: &str| Lesson { start: s, end: e, title: t.into(), location: "B1".into(), ..Default::default() };
        let d = 20000 * 86400;
        Snapshot {
            generated: d,
            lessons: vec![mk(d + 8 * 3600, d + 9 * 3600, "Maths"), mk(d + 10 * 3600, d + 11 * 3600, "Art")],
            absences: vec![Absence { teacher: "J. Peeters".into(), start: d, end: d + 86400, ..Default::default() }],
            absences_known: true,
            ..Default::default()
        }
    }

    #[test]
    fn home_has_hero_and_counts() {
        let d = 20000 * 86400;
        let v = screen(&snap(), d + 7 * 3600, "home", 0, 0);
        assert_eq!(v["hero"]["title"], "Maths");
        assert_eq!(v["items"][1]["sub"], "1 today");
        assert_eq!(v["items"][0]["sub"], "2 lessons · 2 to go");
    }

    #[test]
    fn pages_build() {
        let d = 20000 * 86400;
        let s = snap();
        for p in ["day", "week", "absent", "detail", "home", "nonsense"] {
            let v = screen(&s, d + 9 * 3600 + 1800, p, 0, 1);
            assert!(v["title"].is_string(), "{p}");
        }
        assert_eq!(screen(&s, d, "detail", 0, 99)["items"][0]["title"], "Not found");
    }
}
