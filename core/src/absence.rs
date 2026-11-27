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
            periods: vec![],
        })
        .filter(|a| !a.teacher.is_empty())
        .collect()
}

/// Same person? Case-insensitive; "J. Peeters", "Peeters", "Jan Peeters" and the school page's short "J. P" all match
/// when the first initial (if both have one) and the last name (or its start, for a short form) agree.
/// Either side can list several teachers separated by commas.
pub fn same_teacher(a: &str, b: &str) -> bool {
    a.split(',').any(|x| b.split(',').any(|y| same_one(x, y)))
}

fn tokens(s: &str) -> Vec<String> {
    s.to_lowercase().split(|c: char| c.is_whitespace() || c == '.').filter(|t| !t.is_empty()).map(|t| t.to_string()).collect()
}

fn same_one(a: &str, b: &str) -> bool {
    let (ta, tb) = (tokens(a), tokens(b));
    let (Some(la), Some(lb)) = (ta.last(), tb.last()) else { return false };
    if ta == tb {
        return true;
    }
    let last_ok = la == lb || (la.len() <= 2 && lb.starts_with(la.as_str())) || (lb.len() <= 2 && la.starts_with(lb.as_str()));
    if !last_ok {
        return false;
    }
    // a lone surname matches; with first names on both sides the first letters must agree
    ta.len() == 1 || tb.len() == 1 || ta[0].chars().next() == tb[0].chars().next()
}

/// Mark lessons whose teacher is absent during the lesson, or whose own text says so.
pub fn apply(lessons: &mut [Lesson], absences: &[Absence]) {
    // lesson period k of a day = the k-th distinct start time of that day (what "lesuur 3" means on the school's page)
    let mut slots: std::collections::HashMap<i64, Vec<i64>> = std::collections::HashMap::new();
    for l in lessons.iter() {
        let v = slots.entry(crate::time::day_start(l.start)).or_default();
        if !v.contains(&l.start) {
            v.push(l.start);
        }
    }
    for v in slots.values_mut() {
        v.sort();
    }
    for l in lessons.iter_mut() {
        let period = slots.get(&crate::time::day_start(l.start)).and_then(|v| v.iter().position(|s| *s == l.start)).map_or(0, |i| i as u8 + 1);
        l.absent = is_marked(&l.title)
            || absences.iter().any(|a| {
                a.start < l.end.max(l.start + 1)
                    && a.end > l.start
                    && same_teacher(&a.teacher, &l.teacher)
                    && (a.periods.is_empty() || period == 0 || a.periods.contains(&period))
            });
    }
}

pub fn periods_note(p: &[u8]) -> String {
    match (p.first(), p.last()) {
        (Some(a), Some(b)) if a == b => format!("period {a}"),
        (Some(a), Some(b)) if p.len() as u8 == b - a + 1 => format!("periods {a}-{b}"),
        _ => format!("periods {}", p.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(", ")),
    }
}

/// Teachers who are away on the local day starting at `day` (one entry per teacher).
pub fn on_day(absences: &[Absence], day: i64) -> Vec<&Absence> {
    let d = crate::time::day_start(day);
    let mut v: Vec<&Absence> = absences.iter().filter(|a| a.start < d + 86400 && a.end > d).collect();
    v.sort_by(|a, b| a.teacher.to_lowercase().cmp(&b.teacher.to_lowercase()));
    v.dedup_by(|a, b| a.teacher.eq_ignore_ascii_case(&b.teacher));
    v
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
        assert!(same_teacher("T. D", "Tine Dedecker"));
        assert!(same_teacher("Tine Dedecker, Els Jansen", "E. Jansen"));
        assert!(!same_teacher("T. D", "Els Dedecker"));
    }
}

#[cfg(test)]
mod apply_tests {
    use super::*;
    #[test]
    fn marks_only_overlapping_lessons_of_that_teacher() {
        let mk = |s, e, t: &str| Lesson { start: s, end: e, teacher: t.into(), title: "x".into(), ..Default::default() };
        let mut l = vec![mk(100, 200, "J. Peeters"), mk(300, 400, "J. Peeters"), mk(100, 200, "A. Jansen")];
        apply(&mut l, &[Absence { teacher: "Peeters".into(), start: 50, end: 250, ..Default::default() }]);
        assert_eq!([l[0].absent, l[1].absent, l[2].absent], [true, false, false]);
    }
    #[test]
    fn on_day_lists_each_teacher_once() {
        let ab = |t: &str, s, e| Absence { teacher: t.into(), start: s, end: e, ..Default::default() };
        let v = vec![ab("B", 0, 86400), ab("a", 0, 86400), ab("A", 0, 86400), ab("C", 86400, 172800)];
        let names: Vec<&str> = on_day(&v, 100).iter().map(|a| a.teacher.as_str()).collect();
        assert_eq!(names, vec!["a", "B"]);
    }
}
