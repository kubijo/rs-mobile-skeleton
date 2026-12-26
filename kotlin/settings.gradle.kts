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

// The view every platform shares.
include(":ui")

// The Android app, wherever Nix has built what it is made from. A Mac building only for iOS has
// not, and is spared the Android half.
if (rootDir.parentFile.resolve(".tmp/android/inputs/jniLibs").isDirectory) {
    include(":android")
}
