plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.android)
    alias(libs.plugins.kotlin.compose)
}

val repoRoot: File = rootDir.parentFile

// Everything Gradle is handed rather than makes: the Rust core for each Android CPU, its Kotlin
// bindings, the icon, and `app.toml` as properties. Nix builds them, in its sandbox;
// `just android inputs` links the result here, and every recipe that runs Gradle does that first.
val inputs: File = repoRoot.resolve(".tmp/android/inputs")
val rustLibraries: File = inputs.resolve("jniLibs")
val rustBindings: File = inputs.resolve("kotlin")
val iconResources: File = inputs.resolve("res")
// One directory per CPU, named as Android names it. The flake decides which CPUs there are.
val rustAbis: List<String> =
    rustLibraries.list()?.sorted()
        ?: error("nothing from Nix at $inputs: run `just android inputs`")

// Everything the platforms share comes from `app.toml`, through the same reader the Rust core uses.
val appConfig: Map<String, String> =
    providers
        .fileContents(layout.projectDirectory.file(inputs.resolve("app.properties").path))
        .asText
        .get()
        .lines()
        .filter { "=" in it }
        .associate { it.substringBefore("=") to it.substringAfter("=") }

fun app(key: String): String = appConfig[key] ?: error("app.toml has no `$key`")

android {
    // Where the generated `R` class and the shell's own code live. Not the app's identity:
    // that is `applicationId`, and it comes from `app.toml`.
    namespace = "skeleton.shell"
    compileSdk = app("android.compile_sdk").toInt()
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
            java.srcDir(rustBindings)
            res.srcDir(iconResources)
        }
    }
}

kotlin { compilerOptions { jvmTarget = org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17 } }

dependencies {
    implementation(platform(libs.compose.bom))
    implementation(libs.activity.compose)
    implementation(libs.compose.material3)
    implementation(libs.compose.ui)
    implementation(libs.lifecycle.viewmodel)
    // The `aar` carries JNA's native half for each Android CPU; the plain jar does not.
    implementation("${libs.jna.get()}@aar")
}
