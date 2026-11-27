//! The Rust side of the watch: the screens of the app and the data of the watch face, given to Java through JNI.
//! The watch app itself draws with Android's native views (smooth scrolling, the rotary bezel, little battery); every
//! decision (which lesson is next, who is absent, what a screen shows) is made here, in `smplanner-core`.
use smplanner_core::{plan, update, watchview, Snapshot};

/// Data for the complications: current and next lesson, absent teachers, and when to look again.
pub fn face_json(snapshot_json: &str, now_local: i64) -> String {
    let snap = Snapshot::from_json(snapshot_json);
    plan::face_json(&snap.lessons, &snap.absences, now_local)
}

/// One screen of the app as JSON.
pub fn screen_json(snapshot_json: &str, now_local: i64, page: &str, day: i64, id: i64) -> String {
    watchview::screen_json(snapshot_json, now_local, page, day, id.max(0) as usize)
}

/// "version|url" of a newer release in GitHub's releases.atom feed, or "".
pub fn newer_release(feed: &str, repo: &str, tag_prefix: &str, file_prefix: &str, current: &str) -> String {
    match update::newest_from_atom(feed, repo, tag_prefix, file_prefix) {
        Some((v, url)) if update::semver(&v) > update::semver(current) => format!("{v}|{url}"),
        _ => String::new(),
    }
}

#[cfg(target_os = "android")]
mod jni_exports {
    use jni::{
        objects::{JClass, JString},
        sys::{jlong, jstring},
        JNIEnv,
    };

    fn get(env: &mut JNIEnv, s: &JString) -> String {
        env.get_string(s).map(|s| s.into()).unwrap_or_default()
    }

    fn put(env: &mut JNIEnv, s: String) -> jstring {
        env.new_string(s).map(|j| j.into_raw()).unwrap_or(std::ptr::null_mut())
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_be_smplanner_watch_Native_face<'a>(mut env: JNIEnv<'a>, _c: JClass<'a>, snapshot: JString<'a>, now: jlong) -> jstring {
        let s = get(&mut env, &snapshot);
        let out = std::panic::catch_unwind(|| super::face_json(&s, now)).unwrap_or_else(|_| "{}".into());
        put(&mut env, out)
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_be_smplanner_watch_Native_screen<'a>(
        mut env: JNIEnv<'a>,
        _c: JClass<'a>,
        snapshot: JString<'a>,
        now: jlong,
        page: JString<'a>,
        day: jlong,
        id: jlong,
    ) -> jstring {
        let (s, p) = (get(&mut env, &snapshot), get(&mut env, &page));
        let out = std::panic::catch_unwind(|| super::screen_json(&s, now, &p, day, id)).unwrap_or_else(|_| "{\"title\":\"Planner\",\"items\":[]}".into());
        put(&mut env, out)
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_be_smplanner_watch_Native_newer<'a>(
        mut env: JNIEnv<'a>,
        _c: JClass<'a>,
        feed: JString<'a>,
        repo: JString<'a>,
        tag: JString<'a>,
        file: JString<'a>,
        current: JString<'a>,
    ) -> jstring {
        let (f, r, t, fi, c) = (get(&mut env, &feed), get(&mut env, &repo), get(&mut env, &tag), get(&mut env, &file), get(&mut env, &current));
        let out = std::panic::catch_unwind(|| super::newer_release(&f, &r, &t, &fi, &c)).unwrap_or_default();
        put(&mut env, out)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn empty_snapshot_is_fine() {
        assert!(super::face_json("{}", 1000).contains("refresh_in"));
        assert!(super::screen_json("{}", 1000, "home", 0, 0).contains("Planner"));
        assert_eq!(super::newer_release("", "r", "watch-v", "f", "1.0.0"), "");
    }
}
