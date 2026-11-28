// The watch app: Compose UI (Kotlin) over the Rust core (smplanner-watch, built by scripts/build-apk.sh with cargo-ndk into
// build/jniLibs, reached through JNI). The watch face is a separate tiny package (face/) that travels inside this APK as
// an asset and is installed from the app's own screens.
val cargoVersion = rootProject.file("Cargo.toml").readLines().first { it.startsWith("version") }.split("\"")[1]
val (maj, min, pat) = cargoVersion.split(".").map { it.toInt() }

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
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
        // the phone app's Java (installer, receivers) is the watch's too: one source of truth
        java.srcDirs("../../phone/java", "src/main/java")
        jniLibs.srcDir("../build/jniLibs")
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
        release {
            isMinifyEnabled = true // R8: a smaller, faster app: a watch is slow, an unoptimised build is not smooth
            isShrinkResources = true
            proguardFiles("proguard-rules.pro")
            signingConfig = signingConfigs.getByName("planner")
        }
    }
    packaging { jniLibs.useLegacyPackaging = false }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    kotlin { compilerOptions { jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17) } }
    buildFeatures { compose = true }
}

dependencies {
    implementation(platform("androidx.compose:compose-bom:2025.09.00"))
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.foundation:foundation")
    implementation("androidx.compose.animation:animation")
    implementation("androidx.activity:activity-compose:1.10.1")
    implementation("androidx.core:core-ktx:1.16.0")
    implementation("androidx.wear.watchface:watchface-complications-data-source:1.2.1")
    implementation("androidx.profileinstaller:profileinstaller:1.4.1") // ready-made speed profiles of Compose: smooth from the first start
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.10.2")
}
