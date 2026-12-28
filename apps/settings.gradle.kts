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
