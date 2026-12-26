plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
}

// `app.toml` as properties: the root project reads it once.
val appConfig: Map<String, String> by rootProject.extra

// What Nix built for Android alone: the Rust core for each CPU, the icon, and the card service's
// description. `just android inputs` links it here.
val inputs: File = rootDir.parentFile.resolve(".tmp/android/inputs")
val rustLibraries: File = inputs.resolve("jniLibs")
// One directory per CPU, named as Android names it. The flake decides which CPUs there are.
val rustAbis: List<String> = rustLibraries.list()!!.sorted()

fun app(key: String): String = appConfig[key] ?: error("app.toml has no `$key`")

android {
    // Where the generated `R` class and the shell's own code live. Not the app's identity:
    // that is `applicationId`, and it comes from `app.toml`.
    namespace = "skeleton.shell"
    compileSdk {
        version =
            release(app("android.compile_sdk").toInt()) {
                minorApiLevel = app("android.compile_sdk_minor").toInt()
            }
    }
    buildToolsVersion = app("android.build_tools")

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

    lint {
        lintConfig = file("lint.xml")
        // Findings go to the console, where a headless build can show them.
        textReport = true
    }

    sourceSets {
        named("main") {
            jniLibs.srcDir(rustLibraries)
            res.srcDir(inputs.resolve("res"))
        }
    }
}

kotlin { compilerOptions { jvmTarget = org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17 } }

dependencies {
    // Every screen. The app adds Android's radios and sensors behind the interface it declares.
    implementation(project(":ui"))
    implementation(libs.activity.compose)
    implementation(libs.lifecycle.viewmodel)
    // The wireless lab's ranging, and the coroutines its results arrive on.
    implementation(libs.core.uwb)
    implementation(libs.coroutines.core)
}
