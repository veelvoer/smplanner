//! Absent teachers from the Campus Impuls "studieweekoverzicht" page (the page Smartschool schools use): a table
//! (`table.afw-sw`) with a column per day (header "DINSDAG 17/11") and a row per lesson period. Rows named "Afwezig"
//! list the teachers who are away ("Name (lesuur 1 t/m 5)"); cells with ">>" say a colleague takes over, so the teacher
//! on the left is away for that period.
use scraper::{ElementRef, Html, Selector};

use crate::{absence::periods_note, model::Absence, time::{civil_from_days, days_from_civil}};

fn sel(s: &str) -> Selector {
    Selector::parse(s).expect("static selector")
}

fn text(e: ElementRef) -> String {
    e.text().collect::<Vec<_>>().join(" ").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// "DINSDAG 17/11" -> (17, 11)
fn day_month(s: &str) -> Option<(i64, i64)> {
    let b: Vec<char> = s.chars().collect();
    for i in 0..b.len() {
        if b[i] == '/' {
            let d: String = b[..i].iter().rev().take_while(|c| c.is_ascii_digit()).collect::<Vec<_>>().into_iter().rev().collect();
            let m: String = b[i + 1..].iter().take_while(|c| c.is_ascii_digit()).collect();
            if let (Ok(d), Ok(m)) = (d.parse::<i64>(), m.parse::<i64>()) {
                if (1..=31).contains(&d) && (1..=12).contains(&m) {
                    return Some((d, m));
                }
            }
        }
    }
    None
}

/// The page header carries a year only sometimes: take it when it is there, else the year that puts the week nearest today.
fn page_year(doc: &Html, header_month: i64, today: i64) -> i64 {
    let heading = doc.select(&sel("h1, h2, h3, h4, .titel, .title")).next().map(text).unwrap_or_default();
    let digits: Vec<char> = heading.chars().collect();
    for w in digits.windows(4) {
        let s: String = w.iter().collect();
        if let Ok(y) = s.parse::<i64>() {
            if (2000..2100).contains(&y) && s.chars().all(|c| c.is_ascii_digit()) {
                return y;
            }
        }
    }
    let (ty, tm, _) = civil_from_days(today);
    let drift = header_month - tm;
    if drift > 6 {
        ty - 1
    } else if drift < -6 {
        ty + 1
    } else {
        ty
    }
}

/// "lesuur 1 t/m 5" -> [1,2,3,4,5]; "lesuur 3" -> [3]; nothing recognisable -> [] (the whole day)
pub fn periods_of(s: &str) -> Vec<u8> {
    let low = s.to_lowercase();
    let mut nums: Vec<u8> = Vec::new();
    let mut cur = String::new();
    for c in low.chars().chain(std::iter::once(' ')) {
        if c.is_ascii_digit() {
            cur.push(c);
        } else {
            if !cur.is_empty() {
                if let Ok(n) = cur.parse::<u8>() {
                    if (1..=12).contains(&n) {
                        nums.push(n);
                    }
                }
                cur.clear();
            }
        }
    }
    // a clock time like 08:30 is not a period
    if low.contains(':') || low.contains('.') && nums.len() > 2 {
        return vec![];
    }
    let range = low.contains("t/m") || low.contains("tot") || low.contains('-') || low.contains('–');
    match (nums.as_slice(), range) {
        ([a, b], true) if a <= b => (*a..=*b).collect(),
        ([], _) => vec![],
        (n, _) => n.to_vec(),
    }
}

fn clean_name(s: &str) -> String {
    s.trim().trim_matches(|c: char| c.is_whitespace() || "-:.".contains(c)).to_string()
}

/// `None` when the page has no study-week table (the session expired and this is the login page).
pub fn parse(html: &str, today_days: i64) -> Option<Vec<Absence>> {
    let doc = Html::parse_document(html);
    let table = doc.select(&sel("table.afw-sw")).next()?;
    let (th, tr, cell_sel) = (sel("thead th, thead td"), sel("tbody tr"), sel("th, td"));
    let mut cols: Vec<(usize, i64, i64)> = Vec::new();
    for (i, c) in table.select(&th).enumerate() {
        if let Some((d, m)) = day_month(&text(c)) {
            cols.push((i, d, m));
        }
    }
    if cols.is_empty() {
        if let Some(first) = table.select(&tr).next() {
            for (i, c) in first.select(&cell_sel).enumerate() {
                if let Some((d, m)) = day_month(&text(c)) {
                    cols.push((i, d, m));
                }
            }
        }
    }
    let year = cols.first().map(|(_, _, m)| page_year(&doc, *m, today_days)).unwrap_or_else(|| civil_from_days(today_days).0);
    let day_of = |col: usize| cols.iter().find(|(i, _, _)| *i == col).map(|(_, d, m)| days_from_civil(year, *m, *d) * 86400);

    let mut out: Vec<Absence> = Vec::new();
    let item = sel(".afw-sw-item");
    let group = sel(".afw-sw-groep");
    for row in table.select(&tr) {
        let cells: Vec<ElementRef> = row.select(&cell_sel).collect();
        let Some(head) = cells.first() else { continue };
        let head_text = text(*head);
        let absent_row = row.value().attr("class").unwrap_or("").to_lowercase().contains("afwezig") || head_text.to_lowercase().contains("afwezig");
        let row_period = if absent_row { vec![] } else { periods_of(&head_text).into_iter().take(1).collect() };
        let mut col = 1usize;
        for cell in cells.iter().skip(1) {
            let this = col;
            col += cell.value().attr("colspan").and_then(|s| s.parse::<usize>().ok()).unwrap_or(1).max(1);
            let Some(day) = day_of(this) else { continue };
            if absent_row {
                let groups: Vec<ElementRef> = cell.select(&group).collect();
                let containers = if groups.is_empty() { vec![*cell] } else { groups };
                for c in containers {
                    for part in c.inner_html().split("<br") {
                        // part still starts with the rest of the tag ("/>" or ">")
                        let body = part.split_once('>').map_or(part, |(_, rest)| rest);
                        let line = text_of_fragment(body);
                        if line.is_empty() || line.eq_ignore_ascii_case("afwezig") {
                            continue;
                        }
                        let detail = line.split_once('(').and_then(|(_, r)| r.split_once(')')).map(|(d, _)| d.to_string()).unwrap_or_default();
                        let name = clean_name(line.split('(').next().unwrap_or(""));
                        if name.is_empty() {
                            continue;
                        }
                        let periods = periods_of(if detail.is_empty() { &line } else { &detail });
                        let note = if detail.is_empty() { "Absent".to_string() } else { detail };
                        out.push(Absence { teacher: name, start: day, end: day + 86400, note, periods });
                    }
                }
                continue;
            }
            for it in cell.select(&item) {
                let t = text(it);
                let Some((left, _)) = t.split_once(">>") else { continue };
                let name = clean_name(left.rsplit(" - ").next().unwrap_or(left));
                if name.is_empty() {
                    continue;
                }
                out.push(Absence { teacher: name, start: day, end: day + 86400, note: "Replaced".into(), periods: row_period.clone() });
            }
        }
    }
    Some(merge(out))
}

fn text_of_fragment(s: &str) -> String {
    let f = Html::parse_fragment(s);
    f.root_element().text().collect::<Vec<_>>().join(" ").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// One entry per teacher and day: periods added together; one whole-day entry wins over period entries.
fn merge(list: Vec<Absence>) -> Vec<Absence> {
    let mut out: Vec<Absence> = Vec::new();
    for a in list {
        match out.iter_mut().find(|o| o.start == a.start && o.teacher.eq_ignore_ascii_case(&a.teacher)) {
            Some(o) => {
                if o.periods.is_empty() || a.periods.is_empty() {
                    o.periods.clear();
                    o.note = "Absent".into();
                } else {
                    o.periods.extend(a.periods);
                    o.periods.sort();
                    o.periods.dedup();
                    o.note = periods_note(&o.periods);
                }
            }
            None => {
                let mut a = a;
                if !a.periods.is_empty() {
                    a.note = periods_note(&a.periods);
                }
                out.push(a);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    const PAGE: &str = r#"<html><body><h2>WEEK VAN 16/11</h2>
<table class="afw-sw"><thead><tr><th></th><th>MAANDAG 16/11</th><th>DINSDAG 17/11</th></tr></thead><tbody>
<tr class="afwezig"><th>Afwezig</th><td><div class="afw-sw-groep">Jan Peeters (lesuur 1 t/m 3)<br/>Els Jansen</div></td><td></td></tr>
<tr><th>2</th><td></td><td><div class="afw-sw-item">3A - K. Maes >> L. Dries</div></td></tr>
</tbody></table></body></html>"#;
    #[test]
    fn parses_study_week() {
        let today = days_from_civil(2026, 11, 17);
        let v = parse(PAGE, today).unwrap();
        let peeters = v.iter().find(|a| a.teacher == "Jan Peeters").unwrap();
        assert_eq!(peeters.periods, vec![1, 2, 3]);
        assert_eq!(peeters.start, days_from_civil(2026, 11, 16) * 86400);
        assert!(v.iter().any(|a| a.teacher == "Els Jansen" && a.periods.is_empty()));
        let maes = v.iter().find(|a| a.teacher == "K. Maes").unwrap();
        assert_eq!((maes.periods.clone(), maes.start), (vec![2], days_from_civil(2026, 11, 17) * 86400));
    }
    #[test]
    fn login_page_is_none() {
        assert!(parse("<html><form>log in</form></html>", 0).is_none());
    }
    #[test]
    fn periods() {
        assert_eq!(periods_of("lesuur 2 t/m 4"), vec![2, 3, 4]);
        assert_eq!(periods_of("lesuur 5"), vec![5]);
        assert!(periods_of("08:30-09:20").is_empty());
    }

    #[test]
    fn real_markup_from_the_old_app() {
        let html = r#"<table class="afw-sw"><thead><tr><th></th><th>MAANDAG 16/11</th><th>DINSDAG 17/11</th></tr></thead><tbody>
        <tr><th class="afw-sw-uur">1</th><td><div class="afw-sw-item">3TW - T. D</div></td><td><div class="afw-sw-item zaal-economie">3TW - T. A >> T. B</div></td></tr>
        <tr class="afw-sw-afwezig"><th class="afw-sw-uur">Afwezig</th><td colspan="1"><div class="afw-sw-groep"><strong>Afwezig</strong><br>T. C (lesuur 1 t/m 5)</div></td><td></td></tr>
        </tbody></table>"#;
        let v = parse(html, days_from_civil(2026, 11, 20)).unwrap();
        assert_eq!(v.len(), 2);
        let c = v.iter().find(|a| a.teacher == "T. C").unwrap();
        assert_eq!(c.periods, vec![1, 2, 3, 4, 5]);
        assert_eq!(c.note, "periods 1-5");
        let a = v.iter().find(|a| a.teacher == "T. A").unwrap();
        assert_eq!((a.periods.clone(), a.start), (vec![1], days_from_civil(2026, 11, 17) * 86400));
    }
}
