plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.android)
    alias(libs.plugins.kotlin.compose)
}

val repoRoot: File = rootDir.parentFile

// Everything the platforms share comes from `app.toml`, through the same reader the Rust core uses.
val appConfig: Map<String, String> =
    providers
        .exec {
            workingDir = repoRoot
            commandLine("cargo", "run", "--quiet", "--package", "app-config", "--", "properties")
        }
        .standardOutput
        .asText
        .get()
        .lines()
        .filter { "=" in it }
        .associate { it.substringBefore("=") to it.substringAfter("=") }

fun app(key: String): String = appConfig[key] ?: error("app.toml has no `$key`")

// Android's name for each CPU, and Rust's.
val rustTargets = mapOf("arm64-v8a" to "aarch64-linux-android", "x86_64" to "x86_64-linux-android")

val rustLibraries = layout.buildDirectory.dir("rust/jniLibs")
val rustBindings = layout.buildDirectory.dir("rust/kotlin")
val iconResources = layout.buildDirectory.dir("icon/res")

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
        ndk { abiFilters += rustTargets.keys }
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

// Cargo decides what is out of date, so both tasks always run and leave the rest to it.
val buildRustLibraries by
    tasks.registering(Exec::class) {
        description = "Builds the Rust core for every Android CPU."
        workingDir = repoRoot
        commandLine(
            buildList {
                addAll(listOf("cargo", "ndk", "--platform", app("android.min_sdk")))
                rustTargets.keys.forEach { addAll(listOf("--target", it)) }
                addAll(listOf("--output-dir", rustLibraries.get().asFile.path))
                addAll(listOf("build", "--package", "skeleton-core", "--release"))
            }
        )
    }

val generateRustBindings by
    tasks.registering(Exec::class) {
        description = "Generates the Kotlin bindings for the Rust core."
        workingDir = repoRoot
        commandLine("just", "dev", "bindings", "kotlin", rustBindings.get().asFile.path)
    }

val renderIcons by
    tasks.registering(Exec::class) {
        description = "Renders the launcher icon from the drawing app.toml names."
        workingDir = repoRoot
        commandLine("just", "android", "icons", iconResources.get().asFile.path)
    }

tasks.named("preBuild") { dependsOn(buildRustLibraries, generateRustBindings, renderIcons) }

dependencies {
    implementation(platform(libs.compose.bom))
    implementation(libs.activity.compose)
    implementation(libs.compose.material3)
    implementation(libs.compose.ui)
    implementation(libs.lifecycle.viewmodel)
    // The `aar` carries JNA's native half for each Android CPU; the plain jar does not.
    implementation("${libs.jna.get()}@aar")
}
