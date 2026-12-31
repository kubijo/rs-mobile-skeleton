import groovy.json.JsonSlurper

plugins {
    // Without a version, as it comes with the multiplatform plugin.
    id("org.jetbrains.kotlin.jvm")
    alias(libs.plugins.kotlin.compose)
}

// gallery's Kotlin side, from the checkout Cargo builds its Rust side from.
val metadata = providers.exec {
    val manifest = rootDir.resolveSibling("gallery/Cargo.toml")
    commandLine("cargo", "metadata", "--format-version=1", "--manifest-path=$manifest")
}
val found = JsonSlurper().parseText(metadata.standardOutput.asText.get()) as Map<*, *>
val gallery =
    (found["packages"] as List<*>).map { it as Map<*, *> }.single { it["name"] == "gallery" }

apply(from = File(gallery["manifest_path"] as String).resolveSibling("kotlin/gallery.gradle.kts"))

dependencies {
    implementation(project(":ui"))
    implementation(libs.compose.runtime)
    implementation(libs.compose.foundation)
    implementation(libs.compose.material3)
    implementation(libs.compose.ui)
    implementation(libs.coroutines.core)
}
