plugins {
    alias(libs.plugins.android.application) apply false
    alias(libs.plugins.android.multiplatform.library) apply false
    alias(libs.plugins.kotlin.multiplatform) apply false
    alias(libs.plugins.kotlin.compose) apply false
    alias(libs.plugins.compose.multiplatform) apply false
}

// Everything Gradle is handed rather than makes: the Rust core for each Android CPU, its Kotlin
// bindings, the icon and glyphs, and `app.toml` as properties. Nix builds them, in its sandbox;
// `just android inputs` links the result here, and every recipe that runs Gradle does that first.
val inputs: File = rootDir.parentFile.resolve(".tmp/android/inputs")

if (!inputs.resolve("app.properties").isFile) {
    error("nothing from Nix at $inputs: run `just android inputs`")
}

// Everything the platforms share comes from `app.toml`, through the same reader the Rust core uses.
val appConfig: Map<String, String> =
    providers
        .fileContents(layout.projectDirectory.file(inputs.resolve("app.properties").path))
        .asText
        .get()
        .lines()
        .filter { "=" in it }
        .associate { it.substringBefore("=") to it.substringAfter("=") }

extra["inputs"] = inputs

extra["appConfig"] = appConfig
