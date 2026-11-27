//! Absent teachers. Sources: a separate absence feed (ICS: one event per absence, the summary names the teacher, e.g.
//! "J. Peeters afwezig"), and lessons in the schedule feed that are marked absent in their text.
use crate::{ics::Event, model::{Absence, Lesson}};

const MARKERS: [&str; 7] = ["afwezig", "absent", "abwesend", "niet aanwezig", "ziek", "verhinderd", "absence"];

pub fn is_marked(text: &str) -> bool {
    let t = text.to_lowercase();
    MARKERS.iter().any(|m| t.contains(m))
}

/// "J. Peeters afwezig", "Afwezig: J. Peeters", "Absent - Peeters" -> the name
pub fn teacher_name(summary: &str) -> String {
    let mut s = summary.to_string();
    for m in MARKERS {
        let low = s.to_lowercase();
        if let Some(i) = low.find(m) {
            s.replace_range(i..i + m.len(), " ");
        }
    }
    s.trim_matches(|c: char| c.is_whitespace() || ":-–,()".contains(c)).trim().to_string()
}

/// Every event of an absence feed is an absence (all-day ones cover the whole day).
pub fn from_feed(events: &[Event]) -> Vec<Absence> {
    events
        .iter()
        .filter(|e| !e.cancelled)
        .map(|e| Absence {
            teacher: teacher_name(&e.summary),
            start: e.start,
            end: if e.all_day && e.end <= e.start { e.start + 86400 } else { e.end.max(e.start) },
            note: e.description.lines().next().unwrap_or("").trim().to_string(),
        })
        .filter(|a| !a.teacher.is_empty())
        .collect()
}

/// Same person? Case-insensitive; "J. Peeters" matches "Peeters" and "Jan Peeters".
pub fn same_teacher(a: &str, b: &str) -> bool {
    let (a, b) = (a.trim().to_lowercase(), b.trim().to_lowercase());
    if a.is_empty() || b.is_empty() {
        return false;
    }
    if a == b {
        return true;
    }
    let last = |s: &str| s.split_whitespace().last().unwrap_or("").to_string();
    let first = |s: &str| s.chars().next().unwrap_or(' ');
    let (la, lb) = (last(&a), last(&b));
    la == lb && (a.split_whitespace().count() == 1 || b.split_whitespace().count() == 1 || first(&a) == first(&b))
}

/// Mark lessons whose teacher is absent during the lesson, or whose own text says so.
pub fn apply(lessons: &mut [Lesson], absences: &[Absence]) {
    for l in lessons.iter_mut() {
        l.absent = is_marked(&l.title)
            || absences.iter().any(|a| a.start < l.end.max(l.start + 1) && a.end > l.start && same_teacher(&a.teacher, &l.teacher));
    }
}

/// Absences that are still current or upcoming within `days` days after `now`.
pub fn upcoming(absences: &[Absence], now: i64, days: i64) -> Vec<Absence> {
    let mut v: Vec<Absence> = absences.iter().filter(|a| a.end > now && a.start < now + days * 86400).cloned().collect();
    v.sort_by(|a, b| a.start.cmp(&b.start).then(a.teacher.cmp(&b.teacher)));
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names() {
        assert_eq!(teacher_name("J. Peeters afwezig"), "J. Peeters");
        assert_eq!(teacher_name("Absent: Peeters"), "Peeters");
        assert!(same_teacher("J. Peeters", "Jan Peeters"));
        assert!(!same_teacher("K. Peeters", "Jan Peeters"));
    }
}

#[cfg(test)]
mod apply_tests {
    use super::*;
    #[test]
    fn marks_only_overlapping_lessons_of_that_teacher() {
        let mk = |s, e, t: &str| Lesson { start: s, end: e, teacher: t.into(), title: "x".into(), ..Default::default() };
        let mut l = vec![mk(100, 200, "J. Peeters"), mk(300, 400, "J. Peeters"), mk(100, 200, "A. Jansen")];
        apply(&mut l, &[Absence { teacher: "Peeters".into(), start: 50, end: 250, note: String::new() }]);
        assert_eq!([l[0].absent, l[1].absent, l[2].absent], [true, false, false]);
    }
}
