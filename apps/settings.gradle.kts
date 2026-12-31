pluginManagement {
    repositories {
        google()
        mavenCentral()
        gradlePluginPortal()
    }
}

dependencyResolutionManagement {
    repositoriesMode = RepositoriesMode.FAIL_ON_PROJECT_REPOS
    repositories {
        google()
        mavenCentral()
    }
}

rootProject.name = "skeleton"

include(":ui")

// A Mac building only for iOS has no Android inputs, and is spared this half.
if (rootDir.parentFile.resolve(".tmp/android/inputs/jniLibs").isDirectory) {
    include(":android")
}

// Its build script asks Cargo where gallery is,
// which no other build should wait for.
// `gallery` always sets this property.
if (providers.gradleProperty("gallery.report").isPresent) {
    include(":catalog")
}
