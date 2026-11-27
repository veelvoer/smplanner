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

/// Blocking: call from a thread.
pub fn run(feed_url: &str, absence_url: &str, snapshot_path: &std::path::Path) -> Result<Snapshot, String> {
    run_with(feed_url, absence_url, snapshot_path, &platform::http_get, &platform::tz_offset, local_now())
}

/// The same with the network and the time zone supplied (the background service has no activity to ask).
pub fn run_with(
    feed_url: &str,
    absence_url: &str,
    snapshot_path: &std::path::Path,
    get: &dyn Fn(&str) -> Option<String>,
    off: &dyn Fn(i64) -> i64,
    now: i64,
) -> Result<Snapshot, String> {
    let text = get(&normalize(feed_url)).ok_or("Could not download the calendar link. Check the link and the connection.")?;
    if !text.contains("BEGIN:VCALENDAR") {
        return Err("That link is not a calendar (ICS) feed.".into());
    }
    let events = ics::parse(&text, off);
    let mut lessons = ics::lessons(&events);
    if lessons.is_empty() {
        return Err("The calendar has no lessons in it.".into());
    }
    let mut absences = Vec::new();
    if !absence_url.trim().is_empty() {
        let t = get(&normalize(absence_url)).ok_or("Could not download the absence feed.")?;
        absences = absence::from_feed(&ics::parse(&t, off));
    }
    absence::apply(&mut lessons, &absences);
    // lessons whose own text says the teacher is away also count as absences
    for l in lessons.iter().filter(|l| l.absent && !l.teacher.is_empty()) {
        if !absences.iter().any(|a| absence::same_teacher(&a.teacher, &l.teacher) && a.start < l.end && a.end > l.start) {
            absences.push(smplanner_core::Absence { teacher: l.teacher.clone(), start: l.start, end: l.end, note: l.title.clone() });
        }
    }
    // the watch only needs yesterday onward: a smaller snapshot is a shorter Bluetooth transfer
    let keep_from = now - 86400;
    lessons.retain(|l| l.end >= keep_from);
    absences.retain(|a| a.end >= keep_from);
    let snap = Snapshot { generated: now, lessons, absences };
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
    let off = |t: i64| -> i64 {
        let mut e = env.borrow_mut();
        e.call_static_method("be/smplanner/phone/PlannerActivity", "offset", "(J)J", &[JValue::Long(t)]).ok().and_then(|v| v.j().ok()).unwrap_or(0)
    };
    let utc = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_with(&store.s.feed_url, &store.s.absence_url, &store.snapshot_path(), &get, &off, utc + off(utc))));
    matches!(r, Ok(Ok(_))) as jni::sys::jboolean
}
