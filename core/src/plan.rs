use crate::{model::Lesson, time::{day_start, hhmm}};

/// The lesson running now, if any.
pub fn current(lessons: &[Lesson], now: i64) -> Option<&Lesson> {
    lessons.iter().find(|l| !l.cancelled && l.start <= now && now < l.end)
}

/// The next lesson that has not started yet.
pub fn next(lessons: &[Lesson], now: i64) -> Option<&Lesson> {
    lessons.iter().filter(|l| !l.cancelled && l.start > now).min_by_key(|l| l.start)
}

/// All lessons of the local day starting at `day` (cancelled ones included, so they can be shown struck through).
pub fn day(lessons: &[Lesson], day: i64) -> Vec<&Lesson> {
    let d = day_start(day);
    lessons.iter().filter(|l| l.start >= d && l.start < d + 86400).collect()
}

/// Short line for the watch face: "08:50 Wiskunde", with the day when it is not today.
pub fn headline(l: &Lesson, now: i64) -> String {
    let days = (day_start(l.start) - day_start(now)) / 86400;
    let when = match days {
        0 => hhmm(l.start),
        1 => format!("Tmrw {}", hhmm(l.start)),
        _ => format!("{} {}", crate::time::DAYS_SHORT[crate::time::weekday(l.start)], hhmm(l.start)),
    };
    format!("{when} {}", l.title)
}

/// JSON for the watch face service: what to show now, and when to look again (local-naive seconds).
pub fn face_json(lessons: &[Lesson], absences: &[crate::Absence], now: i64) -> String {
    let cur = current(lessons, now);
    let nxt = next(lessons, now);
    let refresh = [cur.map(|l| l.end), nxt.map(|l| l.start)].into_iter().flatten().min().unwrap_or(now + 3600);
    let l = |x: Option<&Lesson>| {
        x.map(|x| serde_json::json!({"title": x.title, "time": hhmm(x.start), "end": hhmm(x.end), "room": x.location, "teacher": x.teacher,
            "absent": x.absent, "head": headline(x, now)}))
    };
    // absent teachers today, and when the day turns (so the list is right after midnight)
    let today = crate::absence::on_day(absences, now);
    let names: Vec<&str> = today.iter().map(|a| a.teacher.as_str()).collect();
    let midnight = day_start(now) + 86400;
    let refresh = refresh.min(midnight);
    serde_json::json!({"now": l(cur), "next": l(nxt), "absent": {"count": names.len(), "names": names},
        "refresh_in": (refresh - now).clamp(30, 3600)}).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn les(s: i64, e: i64, t: &str) -> Lesson {
        Lesson { start: s, end: e, title: t.into(), ..Default::default() }
    }
    #[test]
    fn next_and_current() {
        let v = vec![les(100, 200, "a"), les(300, 400, "b")];
        assert_eq!(current(&v, 150).unwrap().title, "a");
        assert_eq!(next(&v, 150).unwrap().title, "b");
        assert!(next(&v, 350).is_none());
    }
}
