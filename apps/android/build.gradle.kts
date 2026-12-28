import java.util.Properties

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
}

val appConfig = rootProject.extra["appConfig"] as Properties

// Built by Nix: see `forAndroid` in `infra/nix/platform-inputs.nix`.
val inputs: File = rootDir.parentFile.resolve(".tmp/android/inputs").canonicalFile
val rustLibraries: File = inputs.resolve("jniLibs")
// One directory per CPU, named as Android names it.
val rustAbis: List<String> = rustLibraries.list()!!.sorted()

fun app(key: String): String = appConfig.getProperty(key) ?: error("app.toml has no `$key`")

android {
    // For the code. The app's identity is `applicationId`.
    namespace = "skeleton.shell"
    compileSdk {
        version =
            release(app("android.compile_sdk").toInt()) {
                minorApiLevel = app("android.compile_sdk_minor").toInt()
            }
    }
    buildToolsVersion = app("android.build_tools")
    ndkVersion = app("android.ndk")

    defaultConfig {
        applicationId = app("app.id")
        minSdk = app("android.min_sdk").toInt()
        targetSdk = app("android.target_sdk").toInt()
        versionCode = app("app.build").toInt()
        versionName = app("app.version")
        manifestPlaceholders["appName"] = app("app.name")
        ndk { abiFilters += rustAbis }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    buildFeatures { compose = true }

    lint { lintConfig = file("lint.xml") }

    // JNA still has libraries for these, which the NDK
    // dropped, so nothing here could strip them.
    packaging { jniLibs.excludes += listOf("lib/armeabi/**", "lib/mips/**", "lib/mips64/**") }

    sourceSets {
        named("main") {
            jniLibs.directories.add(rustLibraries.path)
            res.directories.add(inputs.resolve("res").path)
        }
    }
}

// The Android plugin first copies the core to a fixed path
// and keeps its date, which hides a change from this step.
tasks
    .named { it.startsWith("merge") && it.endsWith("NativeLibs") }
    .configureEach { this.inputs.property("rustLibraries", rustLibraries.path) }

// There are no tests here. An editor would still look for
// the classes theirs compile against, which no build makes.
androidComponents {
    beforeVariants { variant ->
        variant.hostTests.values.forEach { it.enable = false }
        variant.deviceTests.values.forEach { it.enable = false }
    }
}

kotlin { compilerOptions { jvmTarget = org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17 } }

dependencies {
    implementation(project(":ui"))
    implementation(libs.activity.compose)
    implementation(libs.lifecycle.viewmodel)
    // Ranging, and the coroutines its results arrive on.
    implementation(libs.core.uwb)
    implementation(libs.coroutines.core)
}
