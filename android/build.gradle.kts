plugins {
    alias(libs.plugins.android.application) apply false
    alias(libs.plugins.android.multiplatform.library) apply false
    alias(libs.plugins.kotlin.multiplatform) apply false
    alias(libs.plugins.kotlin.compose) apply false
    alias(libs.plugins.compose.multiplatform) apply false
}

// What every platform's build is handed rather than makes: the Rust core's Kotlin bindings, the tab
// glyphs as Kotlin, and `app.toml` as properties. Nix builds them, in its sandbox; `just android
// inputs` and `just ios inputs` link the result here, and every recipe that runs Gradle does one of
// them first.
val inputs: File = rootDir.parentFile.resolve(".tmp/shared/inputs")

if (!inputs.resolve("app.properties").isFile) {
    error("nothing from Nix at $inputs: run `just android inputs` or `just ios inputs`")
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
