//! A forgiving iCalendar (RFC 5545) reader for schedule feeds. Recurrence rules are not expanded: schedule exports
//! (Smartschool & co.) list every lesson as its own event.
use crate::{model::Lesson, time::ymd_hms};

#[derive(Clone, Debug, Default)]
pub struct Event {
    pub start: i64,
    pub end: i64,
    pub all_day: bool,
    pub summary: String,
    pub location: String,
    pub description: String,
    pub organizer: String,
    pub cancelled: bool,
}

fn unfold(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in text.replace("\r\n", "\n").replace('\r', "\n").split('\n') {
        if (line.starts_with(' ') || line.starts_with('\t')) && !out.is_empty() {
            out.last_mut().unwrap().push_str(&line[1..]);
        } else {
            out.push(line.to_string());
        }
    }
    out
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('n') | Some('N') => out.push('\n'),
                Some(o) => out.push(o),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// "DTSTART;TZID=X:2026..." -> ("DTSTART", params, value)
fn split(line: &str) -> Option<(String, String, &str)> {
    let colon = line.find(':')?;
    let (head, value) = (&line[..colon], &line[colon + 1..]);
    let (name, params) = head.split_once(';').unwrap_or((head, ""));
    Some((name.to_ascii_uppercase(), params.to_ascii_uppercase(), value))
}

/// Returns (local-naive seconds, all_day). UTC values (`Z`) are shifted with `offset(utc_secs)`.
fn parse_time(params: &str, value: &str, offset: &dyn Fn(i64) -> i64) -> Option<(i64, bool)> {
    let v = value.trim();
    let num = |a: usize, b: usize| v.get(a..b).and_then(|s| s.parse::<i64>().ok());
    let (y, mo, d) = (num(0, 4)?, num(4, 6)?, num(6, 8)?);
    if v.len() == 8 || params.contains("VALUE=DATE") && !v.contains('T') {
        return Some((ymd_hms(y, mo, d, 0, 0, 0), true));
    }
    let (h, mi, s) = (num(9, 11)?, num(11, 13)?, num(13, 15).unwrap_or(0));
    let t = ymd_hms(y, mo, d, h, mi, s);
    if v.ends_with('Z') {
        Some((t + offset(t), false))
    } else {
        // floating or TZID: taken as the viewer's own wall clock time
        Some((t, false))
    }
}

pub fn parse(text: &str, offset: &dyn Fn(i64) -> i64) -> Vec<Event> {
    let mut events = Vec::new();
    let mut cur: Option<Event> = None;
    let mut has_end = false;
    for line in unfold(text) {
        let line = line.trim_end();
        if line.eq_ignore_ascii_case("BEGIN:VEVENT") {
            cur = Some(Event::default());
            has_end = false;
            continue;
        }
        if line.eq_ignore_ascii_case("END:VEVENT") {
            if let Some(mut e) = cur.take() {
                if e.start != 0 {
                    if !has_end || e.end < e.start {
                        e.end = if e.all_day { e.start + 86400 } else { e.start };
                    }
                    events.push(e);
                }
            }
            continue;
        }
        let Some(e) = cur.as_mut() else { continue };
        let Some((name, params, value)) = split(line) else { continue };
        match name.as_str() {
            "DTSTART" => {
                if let Some((t, all)) = parse_time(&params, value, offset) {
                    e.start = t;
                    e.all_day = all;
                }
            }
            "DTEND" => {
                if let Some((t, _)) = parse_time(&params, value, offset) {
                    e.end = t;
                    has_end = true;
                }
            }
            "SUMMARY" => e.summary = unescape(value).trim().to_string(),
            "LOCATION" => e.location = unescape(value).trim().to_string(),
            "DESCRIPTION" => e.description = unescape(value),
            "STATUS" => e.cancelled = value.trim().eq_ignore_ascii_case("CANCELLED"),
            "ORGANIZER" | "ATTENDEE" if e.organizer.is_empty() => {
                // CN=Jan Peeters
                let raw = &line[..line.find(':').unwrap_or(0)];
                if let Some(i) = raw.to_ascii_uppercase().find("CN=") {
                    let cn = &raw[i + 3..];
                    let cn = cn.split(';').next().unwrap_or("").trim_matches('"');
                    e.organizer = cn.to_string();
                }
            }
            _ => {}
        }
    }
    events
}

/// The teacher named in a description ("Teacher: J. Peeters", "Leerkracht: ..."), else the organizer.
pub fn teacher_of(e: &Event) -> String {
    for line in e.description.lines() {
        let l = line.trim();
        if let Some((k, v)) = l.split_once(':') {
            let k = k.trim().to_lowercase();
            if ["teacher", "teachers", "leerkracht", "leerkrachten", "docent", "docenten", "lesgever", "leraar", "organisator", "organisatoren", "prof", "enseignant"].contains(&k.as_str()) {
                return v.trim().to_string();
            }
        }
    }
    e.organizer.clone()
}

/// A value after a "Key:" line in the description ("Vakken: Wiskunde").
pub fn field_of(e: &Event, keys: &[&str]) -> String {
    for line in e.description.lines() {
        if let Some((k, v)) = line.trim().split_once(':') {
            if keys.contains(&k.trim().to_lowercase().as_str()) {
                return v.trim().to_string();
            }
        }
    }
    String::new()
}

/// Smartschool plans free slots as "Leeg moment (nog in te plannen)": not a lesson.
fn is_free_slot(summary: &str) -> bool {
    summary.to_lowercase().contains("leeg moment")
}

/// Timed events with a duration become lessons (all-day events, deadlines without length and free slots are not),
/// sorted by start. The title is the subject ("Vakken: Wiskunde") when the description has it; the event's own title
/// (what the lesson is about) goes to `note`.
pub fn lessons(events: &[Event]) -> Vec<Lesson> {
    let mut v: Vec<Lesson> = events
        .iter()
        .filter(|e| !e.all_day && e.end > e.start && !is_free_slot(&e.summary))
        .map(|e| {
            let subject = field_of(e, &["vakken", "vak", "subject", "subjects"]);
            let (title, note) = if subject.is_empty() || subject.eq_ignore_ascii_case(&e.summary) { (e.summary.clone(), String::new()) } else { (subject, e.summary.clone()) };
            Lesson {
                start: e.start,
                end: e.end,
                title,
                note,
                location: e.location.clone(),
                teacher: teacher_of(e),
                cancelled: e.cancelled,
                absent: false,
            }
        })
        .collect();
    v.sort_by_key(|l| (l.start, l.end));
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    const ICS: &str = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nDTSTART:20261127T073000Z\r\nDTEND:20261127T082000Z\r\nSUMMARY:Wiskunde\\, 5A\r\nLOCATION:B204\r\nDESCRIPTION:Leerkracht: J. Peeters\\nHuiswerk\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20261128\r\nSUMMARY:Pedagogische studiedag\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
    #[test]
    fn parses() {
        let ev = parse(ICS, &|_| 3600);
        assert_eq!(ev.len(), 2);
        assert_eq!(ev[0].summary, "Wiskunde, 5A");
        assert_eq!(teacher_of(&ev[0]), "J. Peeters");
        assert_eq!(ev[0].start, ymd_hms(2026, 11, 27, 8, 30, 0));
        assert!(ev[1].all_day);
        assert_eq!(lessons(&ev).len(), 1);
    }
}

#[cfg(test)]
mod more_tests {
    use super::*;
    #[test]
    fn folded_lines_cancelled_and_tzid() {
        let t = "BEGIN:VEVENT\nDTSTART;TZID=Europe/Brussels:20261127T083000\nDTEND;TZID=Europe/Brussels:20261127T092000\nSUMMARY:Ned\n erlands\nSTATUS:CANCELLED\nATTENDEE;CN=\"Jan Peeters\":mailto:x@y\nEND:VEVENT\n";
        let ev = parse(t, &|_| 3600);
        assert_eq!(ev[0].summary, "Nederlands");
        assert!(ev[0].cancelled);
        assert_eq!(ev[0].start, ymd_hms(2026, 11, 27, 8, 30, 0));
        assert_eq!(ev[0].organizer, "Jan Peeters");
    }
    #[test]
    fn bad_input_does_not_panic() {
        assert!(parse("garbage\nDTSTART:zz\nEND:VEVENT", &|_| 0).is_empty());
    }
    #[test]
    fn smartschool_feed_shapes() {
        let t = "BEGIN:VEVENT\nDTSTART:20261127T124000Z\nDTEND:20261127T133000Z\nSUMMARY:Oefeningen tekentabel\nLOCATION:Swet\nDESCRIPTION:Leerkrachten: Tine Dedecker\\nKlassen en/of leerlingen: 5BTC\\nVakken: Wiskunde\nEND:VEVENT\nBEGIN:VEVENT\nDTSTART:20261203T143000Z\nDTEND:20261203T152000Z\nSUMMARY:Leeg moment (nog in te plannen)\nEND:VEVENT\nBEGIN:VEVENT\nDTSTART:20261203T143000Z\nDTEND:20261203T143000Z\nSUMMARY:Toets: x\nEND:VEVENT\n";
        let l = lessons(&parse(t, &|_| 3600));
        assert_eq!(l.len(), 1);
        assert_eq!((l[0].title.as_str(), l[0].note.as_str(), l[0].teacher.as_str()), ("Wiskunde", "Oefeningen tekentabel", "Tine Dedecker"));
    }
}
