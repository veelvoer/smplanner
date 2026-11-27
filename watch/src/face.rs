//! What the watch face asks the Rust core: given the cached snapshot and the local time, what is the current and next
//! lesson, and when to look again. Called from `FaceNative.face` (Java) by the complication service.
use smplanner_core::{plan, Snapshot};

pub fn json(snapshot_json: &str, now_local: i64) -> String {
    let snap = Snapshot::from_json(snapshot_json);
    plan::face_json(&snap.lessons, &snap.absences, now_local)
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_be_smplanner_watch_FaceNative_face<'a>(
    mut env: jni::JNIEnv<'a>,
    _class: jni::objects::JClass<'a>,
    snapshot: jni::objects::JString<'a>,
    now_local: jni::sys::jlong,
) -> jni::sys::jstring {
    let s: String = env.get_string(&snapshot).map(|s| s.into()).unwrap_or_default();
    let out = std::panic::catch_unwind(|| json(&s, now_local)).unwrap_or_else(|_| "{}".into());
    env.new_string(out).map(|j| j.into_raw()).unwrap_or(std::ptr::null_mut())
}

#[cfg(test)]
mod tests {
    #[test]
    fn empty_snapshot_is_fine() {
        let j = super::json("{}", 1000);
        assert!(j.contains("refresh_in"));
    }
}
