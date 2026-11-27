//! Fetch the feeds, parse them (Rust, in `smplanner-core`), mark absent teachers, write the snapshot for the watch.
use smplanner_core::{absence, ics, Snapshot};

use crate::platform;

/// "webcal://x" -> "https://x"
pub fn normalize(url: &str) -> String {
    let u = url.trim();
    if let Some(rest) = u.strip_prefix("webcal://") {
        format!("https://{rest}")
    } else {
        u.to_string()
    }
}

pub fn local_now() -> i64 {
    let utc = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    utc + platform::tz_offset(utc)
}

/// Where the school lists absent teachers (the study-week overview). The session comes from the in-app login.
pub const CAMPUS_URL: &str = "https://campusimpuls.be/it/studieweekoverzicht/";
pub const COOKIE_FILE: &str = "campus.cookie";

/// The outside world, so the background service (no activity) and the app share one code path.
pub struct Net<'a> {
    pub get: &'a dyn Fn(&str) -> Option<String>,
    pub get_auth: &'a dyn Fn(&str, &str) -> Option<String>,
    pub off: &'a dyn Fn(i64) -> i64,
    /// why the last download failed (shown to the user)
    pub why: &'a dyn Fn() -> String,
}

/// Blocking: call from a thread.
pub fn run(feed_url: &str, absence_url: &str, snapshot_path: &std::path::Path) -> Result<Snapshot, String> {
    let net = Net { get: &platform::http_get, get_auth: &platform::http_get_auth, off: &platform::tz_offset, why: &platform::http_error };
    run_with(feed_url, absence_url, snapshot_path, &net, local_now())
}

pub fn logged_in(dir: &std::path::Path) -> bool {
    std::fs::read_to_string(dir.join(COOKIE_FILE)).is_ok_and(|c| !c.trim().is_empty())
}

pub fn log_out(dir: &std::path::Path) {
    let _ = std::fs::remove_file(dir.join(COOKIE_FILE));
}

pub fn run_with(feed_url: &str, absence_url: &str, snapshot_path: &std::path::Path, net: &Net, now: i64) -> Result<Snapshot, String> {
    let text = (net.get)(&normalize(feed_url)).ok_or_else(|| {
        let why = (net.why)();
        format!("Could not download the calendar link{}. Check the link and the connection.", if why.is_empty() { String::new() } else { format!(" ({why})") })
    })?;
    if !text.contains("BEGIN:VCALENDAR") {
        return Err(format!("That link did not give a calendar (ICS) feed. It starts with: {}", text.chars().take(60).collect::<String>().replace('\n', " ")));
    }
    let events = ics::parse(&text, net.off);
    let mut lessons = ics::lessons(&events);
    if lessons.is_empty() {
        return Err("The calendar has no lessons in it.".into());
    }
    let mut absences = Vec::new();
    let (mut notice, mut known) = (String::new(), false);
    if !absence_url.trim().is_empty() {
        let t = (net.get)(&normalize(absence_url)).ok_or("Could not download the absence feed.")?;
        absences = absence::from_feed(&ics::parse(&t, net.off));
        known = true;
    }
    // the school's own absence page, through the login done in the app
    let dir = snapshot_path.parent().unwrap_or(std::path::Path::new("."));
    let cookie = std::fs::read_to_string(dir.join(COOKIE_FILE)).unwrap_or_default();
    if !cookie.trim().is_empty() {
        match (net.get_auth)(CAMPUS_URL, cookie.trim()).map(|h| smplanner_core::campus::parse(&h, now.div_euclid(86400))) {
            Some(Some(list)) => {
                absences.extend(list);
                known = true;
            }
            Some(None) => notice = "Your Campus Impuls login expired. Log in again to see absent teachers.".into(),
            None => notice = "Could not reach Campus Impuls, absent teachers may be out of date.".into(),
        }
    }
    absence::apply(&mut lessons, &absences);
    // lessons whose own text says the teacher is away also count as absences
    for l in lessons.iter().filter(|l| l.absent && !l.teacher.is_empty()) {
        if !absences.iter().any(|a| absence::same_teacher(&a.teacher, &l.teacher) && a.start < l.end && a.end > l.start) {
            absences.push(smplanner_core::Absence { teacher: l.teacher.clone(), start: l.start, end: l.end, note: l.title.clone(), periods: vec![] });
        }
    }
    // the watch only needs yesterday onward: a smaller snapshot is a shorter Bluetooth transfer
    let keep_from = now - 86400;
    lessons.retain(|l| l.end >= keep_from);
    absences.retain(|a| a.end >= keep_from);
    let snap = Snapshot { generated: now, lessons, absences, notice, absences_known: known };
    let tmp = snapshot_path.with_extension("json.tmp");
    std::fs::write(&tmp, snap.to_json()).and_then(|_| std::fs::rename(&tmp, snapshot_path)).map_err(|e| format!("Could not save: {e}"))?;
    Ok(snap)
}

/// Called by `BridgeService` when the watch asks and the snapshot is old: fetch again, in this process, without the
/// activity. Java does the network and the time zone through static methods.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_be_smplanner_phone_BridgeService_nativeSync<'a>(
    mut env: jni::JNIEnv<'a>,
    _class: jni::objects::JClass<'a>,
    dir: jni::objects::JString<'a>,
) -> jni::sys::jboolean {
    use jni::objects::{JString, JValue};
    let dir: String = env.get_string(&dir).map(|s| s.into()).unwrap_or_default();
    let store = crate::store::Store::load(std::path::PathBuf::from(dir));
    if store.s.feed_url.is_empty() {
        return 0;
    }
    let env = std::cell::RefCell::new(env);
    let get = |url: &str| -> Option<String> {
        let mut e = env.borrow_mut();
        let js = e.new_string(url).ok()?;
        let o = e.call_static_method("be/smplanner/phone/PlannerActivity", "fetch", "(Ljava/lang/String;)Ljava/lang/String;", &[JValue::Object(&js)]).ok()?.l().ok()?;
        let s: String = e.get_string(&JString::from(o)).ok()?.into();
        (!s.is_empty()).then_some(s)
    };
    let get_auth = |url: &str, cookie: &str| -> Option<String> {
        let mut e = env.borrow_mut();
        let (ju, jc) = (e.new_string(url).ok()?, e.new_string(cookie).ok()?);
        let o = e
            .call_static_method("be/smplanner/phone/PlannerActivity", "fetchAuth", "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;", &[JValue::Object(&ju), JValue::Object(&jc)])
            .ok()?
            .l()
            .ok()?;
        let s: String = e.get_string(&JString::from(o)).ok()?.into();
        (!s.is_empty()).then_some(s)
    };
    let off = |t: i64| -> i64 {
        let mut e = env.borrow_mut();
        e.call_static_method("be/smplanner/phone/PlannerActivity", "offset", "(J)J", &[JValue::Long(t)]).ok().and_then(|v| v.j().ok()).unwrap_or(0)
    };
    let utc = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_with(&store.s.feed_url, &store.s.absence_url, &store.snapshot_path(), &Net { get: &get, get_auth: &get_auth, off: &off, why: &|| String::new() }, utc + off(utc))));
    matches!(r, Ok(Ok(_))) as jni::sys::jboolean
}
