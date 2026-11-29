//! What the phone itself provides: system bar insets, the system colors (Material You), dark mode, haptics, small
//! HTTP requests, the clipboard, the time zone and installing updates. On Android through the Java part
//! (PlannerActivity), on the desktop test build with simple stand-ins.

#[cfg(target_os = "android")]
mod imp {
    use jni::{
        objects::{JIntArray, JObject, JString, JValue},
        JNIEnv, JavaVM,
    };
    use std::sync::OnceLock;

    static APP: OnceLock<android_activity::AndroidApp> = OnceLock::new();

    pub fn init(app: &android_activity::AndroidApp) {
        let _ = APP.set(app.clone());
    }

    pub fn call<R>(f: impl FnOnce(&mut JNIEnv, &JObject) -> jni::errors::Result<R>) -> Option<R> {
        let app = APP.get()?;
        let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr() as *mut _) }.ok()?;
        let mut env = vm.attach_current_thread_permanently().ok()?;
        let activity = unsafe { JObject::from_raw(app.activity_as_ptr() as jni::sys::jobject) };
        let r = f(&mut env, &activity);
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_describe();
            let _ = env.exception_clear();
            return None;
        }
        r.ok()
    }

    pub fn ints(env: &mut JNIEnv, obj: JObject) -> jni::errors::Result<Vec<i32>> {
        let arr = JIntArray::from(obj);
        let n = env.get_array_length(&arr)? as usize;
        let mut v = vec![0i32; n];
        env.get_int_array_region(&arr, 0, &mut v)?;
        Ok(v)
    }

    pub fn string(env: &mut JNIEnv, obj: JObject) -> jni::errors::Result<String> {
        let s = JString::from(obj);
        let text: String = env.get_string(&s)?.into();
        Ok(text)
    }

    pub fn insets() -> [i32; 5] {
        call(|env, a| {
            let o = env.call_method(a, "getInsets", "()[I", &[])?.l()?;
            ints(env, o)
        })
        .and_then(|v| v.try_into().ok())
        .unwrap_or([0; 5])
    }

    pub fn dark() -> Option<bool> {
        call(|env, a| env.call_method(a, "isDark", "()Z", &[])?.z())
    }

    /// 0 off, 1 on, 2 waiting for the Bluetooth permission, 3 no Bluetooth
    pub fn watch_bridge(on: bool) -> i32 {
        call(|env, a| env.call_method(a, "watchBridge", "(Z)I", &[JValue::Bool(on as u8)])?.i()).unwrap_or(0)
    }

    pub fn watch_bridge_state() -> i32 {
        call(|env, a| env.call_method(a, "watchBridgeState", "()I", &[])?.i()).unwrap_or(0)
    }

    pub fn system_colors() -> Vec<u32> {
        call(|env, a| {
            let o = env.call_method(a, "systemColors", "()[I", &[])?.l()?;
            ints(env, o)
        })
        .unwrap_or_default()
        .into_iter()
        .map(|c| c as u32)
        .collect()
    }

    fn void_bool(name: &str, on: bool) {
        call(|env, a| env.call_method(a, name, "(Z)V", &[JValue::Bool(on as u8)]).map(|_| ()));
    }

    pub fn light_bars(light: bool) {
        void_bool("lightBars", light)
    }

    pub fn haptic(kind: i32) {
        call(|env, a| env.call_method(a, "haptic", "(I)V", &[JValue::Int(kind)]).map(|_| ()));
    }

    fn void_str(name: &str, s: &str) {
        call(|env, a| {
            let js = env.new_string(s)?;
            env.call_method(a, name, "(Ljava/lang/String;)V", &[JValue::Object(&js)]).map(|_| ())
        });
    }

    pub fn open_url(url: &str) {
        void_str("openUrl", url)
    }

    /// UTC offset in seconds of the device time zone at a UTC time.
    pub fn tz_offset(utc: i64) -> i64 {
        call(|env, a| env.call_method(a, "tzOffset", "(J)J", &[JValue::Long(utc)])?.j()).unwrap_or(0)
    }

    pub fn clipboard() -> String {
        call(|env, a| {
            let o = env.call_method(a, "clipboard", "()Ljava/lang/String;", &[])?.l()?;
            string(env, o)
        })
        .unwrap_or_default()
    }

    pub fn http_get(url: &str) -> Option<String> {
        call(|env, a| {
            let js = env.new_string(url)?;
            let o = env.call_method(a, "httpGet", "(Ljava/lang/String;)Ljava/lang/String;", &[JValue::Object(&js)])?.l()?;
            string(env, o)
        })
        .filter(|s| !s.is_empty())
    }

    /// A GET with the school login's cookies.
    pub fn http_get_auth(url: &str, cookie: &str) -> Option<String> {
        call(|env, a| {
            let (ju, jc) = (env.new_string(url)?, env.new_string(cookie)?);
            let o = env
                .call_method(a, "httpGetAuth", "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;", &[JValue::Object(&ju), JValue::Object(&jc)])?
                .l()?;
            string(env, o)
        })
        .filter(|s| !s.is_empty())
    }

    /// Open the in-app login for the school's absence page; true when the login screen was started.
    pub fn campus_login() {
        call(|env, a| env.call_method(a, "campusLogin", "()V", &[]).map(|_| ()));
    }

    /// Why the last `http_get` failed.
    pub fn http_error() -> String {
        call(|env, a| {
            let o = env.call_method(a, "httpError", "()Ljava/lang/String;", &[])?.l()?;
            string(env, o)
        })
        .unwrap_or_default()
    }

    /// Keep the newest watch app on the phone, for the watch to fetch over Bluetooth.
    pub fn watch_apk_fetch(version: &str, url: &str) {
        call(|env, a| {
            let (v, u) = (env.new_string(version)?, env.new_string(url)?);
            env.call_method(a, "watchApkFetch", "(Ljava/lang/String;Ljava/lang/String;)V", &[JValue::Object(&v), JValue::Object(&u)]).map(|_| ())
        });
    }

    /// (state, progress): 0 idle, 1 downloading, 2 ready, 3 failed
    pub fn watch_apk_status() -> (i32, i32) {
        call(|env, a| {
            let o = env.call_method(a, "watchApkStatus", "()[I", &[])?.l()?;
            ints(env, o)
        })
        .map(|v| (v.first().copied().unwrap_or(0), v.get(1).copied().unwrap_or(0)))
        .unwrap_or((0, 0))
    }

    pub fn watch_apk_version() -> String {
        call(|env, a| {
            let o = env.call_method(a, "watchApkVersion", "()Ljava/lang/String;", &[])?.l()?;
            string(env, o)
        })
        .unwrap_or_default()
    }

    pub fn watch_apk_error() -> String {
        call(|env, a| {
            let o = env.call_method(a, "watchApkError", "()Ljava/lang/String;", &[])?.l()?;
            string(env, o)
        })
        .unwrap_or_default()
    }

    pub fn install_update(url: &str) {
        void_str("installUpdate", url)
    }

    /// (state, progress): 0 idle, 1 downloading, 2 waiting for the user's OK, 3 failed, 4 installed
    pub fn update_status() -> (i32, i32) {
        call(|env, a| {
            let o = env.call_method(a, "updateStatus", "()[I", &[])?.l()?;
            ints(env, o)
        })
        .map(|v| (v.first().copied().unwrap_or(0), v.get(1).copied().unwrap_or(0)))
        .unwrap_or((0, 0))
    }

    pub fn update_error() -> String {
        call(|env, a| {
            let o = env.call_method(a, "updateError", "()Ljava/lang/String;", &[])?.l()?;
            string(env, o)
        })
        .unwrap_or_default()
    }
}

#[cfg(not(target_os = "android"))]
mod imp {
    pub fn insets() -> [i32; 5] {
        // a phone-like status bar and gesture bar in the desktop test window (SMPLANNER_INSETS=top,bottom)
        std::env::var("SMPLANNER_INSETS")
            .ok()
            .and_then(|v| {
                let mut it = v.split(',').filter_map(|n| n.trim().parse().ok());
                Some([it.next()?, it.next()?, 0, 0, 0])
            })
            .unwrap_or([0; 5])
    }
    pub fn watch_bridge(on: bool) -> i32 {
        i32::from(on)
    }
    pub fn watch_bridge_state() -> i32 {
        1
    }
    pub fn dark() -> Option<bool> {
        std::env::var("SMPLANNER_LIGHT").ok().map(|_| false).or(Some(true))
    }
    pub fn system_colors() -> Vec<u32> {
        vec![]
    }
    pub fn tz_offset(_: i64) -> i64 {
        0
    }
    pub fn clipboard() -> String {
        std::process::Command::new("wl-paste").output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default()
    }
    pub fn light_bars(_: bool) {}
    pub fn haptic(_: i32) {}
    pub fn open_url(url: &str) {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
    pub fn http_get(url: &str) -> Option<String> {
        let out = std::process::Command::new("curl").args(["-sfL", "--max-time", "10", "-H", "User-Agent: SmartPlanner", url]).output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).to_string())
    }
    pub fn http_get_auth(_: &str, _: &str) -> Option<String> {
        None
    }
    pub fn campus_login() {}
    pub fn http_error() -> String {
        String::new()
    }
    pub fn watch_apk_fetch(_: &str, _: &str) {}
    pub fn watch_apk_status() -> (i32, i32) {
        (0, 0)
    }
    pub fn watch_apk_version() -> String {
        String::new()
    }
    pub fn watch_apk_error() -> String {
        String::new()
    }
    pub fn install_update(url: &str) {
        open_url(url)
    }
    pub fn update_status() -> (i32, i32) {
        (0, 0)
    }
    pub fn update_error() -> String {
        String::new()
    }
}

pub use imp::*;
