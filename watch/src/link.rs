//! The link to the phone over Bluetooth: the phone's Smart Planner app answers with its newest snapshot. Java
//! (`WatchActivity.btFetch`) holds the socket and saves `snapshot.json`; nothing here touches Wi-Fi.

/// What Bluetooth is doing: 0 ready, 1 no permission, 2 Bluetooth off, 3 no paired phone, 4 no Bluetooth.
#[cfg(target_os = "android")]
pub fn state() -> i32 {
    crate::platform::call(|env, a| env.call_method(a, "btState", "()I", &[])?.i()).unwrap_or(4)
}

/// Blocking: call from a thread. Ok when `snapshot.json` was refreshed.
#[cfg(target_os = "android")]
pub fn fetch() -> Result<(), String> {
    match state() {
        1 => return Err("Allow Bluetooth for this app".into()),
        2 => return Err("Bluetooth is off".into()),
        3 => return Err("Pair the watch with your phone first".into()),
        4 => return Err("No Bluetooth".into()),
        _ => {}
    }
    let ok = crate::platform::call(|env, a| env.call_method(a, "btFetch", "()Z", &[])?.z()).unwrap_or(false);
    if ok {
        return Ok(());
    }
    let why = crate::platform::call(|env, a| {
        let o = env.call_method(a, "btError", "()Ljava/lang/String;", &[])?.l()?;
        crate::platform::string(env, o)
    })
    .unwrap_or_default();
    Err(format!("Could not reach your phone. Is Smart Planner open there, with the watch switch on? {why}"))
}

#[cfg(target_os = "android")]
pub fn finish() {
    crate::platform::call(|env, a| env.call_method(a, "finish", "()V", &[]).map(|_| ()));
}

#[cfg(not(target_os = "android"))]
pub fn state() -> i32 {
    0
}

/// Desktop test build: copy the snapshot named by SMPLANNER_SNAPSHOT (made by the phone build) into place.
#[cfg(not(target_os = "android"))]
pub fn fetch() -> Result<(), String> {
    Err("No phone on the desktop build: put snapshot.json in the data folder".into())
}

#[cfg(not(target_os = "android"))]
pub fn finish() {
    std::process::exit(0);
}
