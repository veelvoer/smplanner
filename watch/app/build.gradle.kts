// The watch app is Rust (a NativeActivity, built by scripts/build-apk.sh with cargo-ndk into build/jniLibs). Gradle only
// packs it with the small Java part and the androidx complication library the watch face needs.
val cargoVersion = rootProject.file("Cargo.toml").readLines().first { it.startsWith("version") }.split("\"")[1]
val (maj, min, pat) = cargoVersion.split(".").map { it.toInt() }

plugins {
    id("com.android.application")
}

android {
    namespace = "be.smplanner.watch"
    compileSdk = 35
    defaultConfig {
        applicationId = "be.smplanner.watch"
        minSdk = 30 // Wear OS 3 (Galaxy Watch 4)
        targetSdk = 34
        versionCode = maj * 10000 + min * 100 + pat
        versionName = cargoVersion
        ndk { abiFilters += listOf("arm64-v8a", "armeabi-v7a") }
    }
    sourceSets.getByName("main") {
        // the phone app's Java (activity, installer) is the watch's too: one source of truth
        java.srcDirs("../../phone/java", "src/main/java")
        jniLibs.srcDir("../build/jniLibs")
        // the watch face (Watch Face Format: res/raw/watchface.xml and its strings and pictures) ships inside this app
        res.srcDirs("src/main/res", "../../face/res")
    }
    // Updates install only over an app signed with the same key: SMPLANNER_KS & co., else the Android debug key
    val ks = System.getenv("SMPLANNER_KS")
    signingConfigs {
        create("planner") {
            if (ks != null) {
                storeFile = file(ks)
                storePassword = System.getenv("SMPLANNER_KS_PASS")
                keyAlias = System.getenv("SMPLANNER_KEY_ALIAS")
                keyPassword = System.getenv("SMPLANNER_KEY_PASS")
            } else {
                storeFile = file(System.getProperty("user.home") + "/.android/debug.keystore")
                storePassword = "android"
                keyAlias = "androiddebugkey"
                keyPassword = "android"
            }
        }
    }
    buildTypes {
        release { signingConfig = signingConfigs.getByName("planner") }
    }
    packaging { jniLibs.useLegacyPackaging = false }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

dependencies {
    implementation("androidx.wear.watchface:watchface-complications-data-source:1.2.1")
}
