import java.util.Properties

plugins {
    alias(libs.plugins.android.application) apply false
    alias(libs.plugins.android.multiplatform.library) apply false
    alias(libs.plugins.kotlin.multiplatform) apply false
    alias(libs.plugins.kotlin.compose) apply false
    alias(libs.plugins.compose.multiplatform) apply false
}

// Built by Nix: see `shared` in `infra/nix/platform-inputs.nix`.
//
// Links to Nix's store are resolved wherever they are read.
// Nix gives every file the same date, so behind a link
// Gradle takes a changed file of the same size for the old one.
val inputs: File = rootDir.parentFile.resolve(".tmp/shared/inputs").canonicalFile

if (!inputs.resolve("app.properties").isFile) {
    error("nothing from Nix at $inputs: run `just android::inputs` or `just ios::inputs`")
}

// `app.toml`, by `section.key`. Not read with `load`,
// which would take a backslash in a value for an escape.
val appConfig = Properties()

providers
    .fileContents(layout.projectDirectory.file(inputs.resolve("app.properties").path))
    .asText
    .get()
    .lines()
    .filter { "=" in it }
    .forEach { appConfig.setProperty(it.substringBefore("="), it.substringAfter("=")) }

extra["inputs"] = inputs

extra["appConfig"] = appConfig
