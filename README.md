# Smart Planner

A planner for the Galaxy Watch 4 (Wear OS) and its phone. Written in Rust.

- **Phone app**: paste your schedule's ICS export link (`https://` or `webcal://`), see today, the week, the next lesson
  and which teachers are absent. Material 3 Expressive, the same toolkit as Oxide Remote.
- **Watch app**: next lesson, today and absent teachers on the round screen (rotary bezel scrolls). The phone fetches,
  the watch gets the planner over Bluetooth, so the watch never needs Wi-Fi for its data.
- **Watch face** (`face/`): time and a pill with *when and what is your next lesson*, fed by the watch app's complication.

## Layout

| dir | what |
|---|---|
| `core/` | Rust core: ICS parser, next lesson, absent teachers, update check (unit tested: `cargo test`) |
| `phone/` | egui app (NativeActivity) + a small Java part (installer, Bluetooth service) |
| `watch/` | egui round app + Java (Bluetooth client, complication service), packed with Gradle |
| `face/` | Watch Face Format face (XML only) |

## Absent teachers

Where the school lists them (Campus Impuls "studieweekoverzicht", the page Smartschool schools use), read with your own
login: *Settings > School login* opens the school's login page inside the app (the password never reaches the app). The
session is kept in the app's private files and renewed by logging in again when it expires. Rows "Afwezig ... (lesuur 1
t/m 5)" and substitutions (`A >> B`) are read by the Rust parser in `core/src/campus.rs` (unit tested on the page markup).

Visible everywhere: a red banner under the next lesson on the phone ("2 absent today" with names and periods), the
Absent tab, an "absent today" block right after the next lesson on the watch, a lesson chip "Absent" when a lesson's
teacher is away, and a second pill on the watch face. Period *k* of a day means the day's k-th lesson start in your
calendar.

Optional extras: a second ICS feed (`J. Peeters afwezig`), and lessons whose own text says the teacher is away.

## Build

Needs the Android SDK + NDK, `cargo-ndk`, the `aarch64-linux-android` target, a JDK.

    phone/scripts/build-apk.sh   # smplanner-phone-X.apk
    watch/scripts/build-apk.sh   # smplanner-watch-X.apk
    face/scripts/build-apk.sh    # smplanner-face-X.apk

Signing: `SMPLANNER_KS`, `SMPLANNER_KS_PASS`, `SMPLANNER_KEY_ALIAS`, `SMPLANNER_KEY_PASS` (else the Android debug key).
Use the same key for every release: an update installs only over an app signed with the same key.

## Install

Phone: install `smplanner-phone-X.apk`. Watch: wireless ADB (Settings > About watch > Software info, tap Software version
7x; Developer options > ADB/Wireless debugging), then `adb install -r smplanner-watch-X.apk smplanner-face-X.apk`.
Pair the watch with the phone, switch *Watch* on in the phone settings, open the app on both. On the watch, pick the
*Smart Planner* face and set its pill to *Smart Planner > Next lesson* if it is not already.

## Updates (as in Oxide Remote)

`phone/scripts/release.sh` and `watch/scripts/release.sh` build and publish a GitHub release (`phone-vX.Y.Z`,
`watch-vX.Y.Z`; needs `gh`). The apps read `releases.atom`, compare versions, download the APK and hand it to Android's
installer (Settings > Updates on the phone, "Check for update" on the watch). Set the repo in `SOURCE`/`RELEASES`
(`app.rs`, now `veelvoer/smplanner`). The watch face has no code and is updated by installing a new APK.

## Battery

Nothing polls. The phone fetches only when the data is older than 15 minutes (on open, or when the watch asks while
the app is closed). The watch asks over Bluetooth only when its copy is older than 10 minutes. The watch face wakes only
at lesson changes (one inexact alarm), never on a timer. Screens repaint once a minute, and only while visible.

## Releases

Download the APKs from the [Releases](https://github.com/veelvoer/smplanner/releases) page: `smplanner-phone-X.apk`
(`phone-vX`), `smplanner-watch-X.apk` (`watch-vX`) and `smplanner-face-X.apk` (`face-vX`). All are signed with the same
key, so later versions install over earlier ones. Build your own with your own key and updates from here will not install.
