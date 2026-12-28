import java.util.Properties
import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    alias(libs.plugins.kotlin.multiplatform)
    alias(libs.plugins.android.multiplatform.library)
    alias(libs.plugins.kotlin.compose)
    alias(libs.plugins.compose.multiplatform)
}

val inputs = rootProject.extra["inputs"] as File
val appConfig = rootProject.extra["appConfig"] as Properties

fun app(key: String): String = appConfig.getProperty(key) ?: error("app.toml has no `$key`")

// The Rust core in Kotlin, one directory per source set.
val bindings: File = inputs.resolve("bindings")

// How Kotlin calls and links the core on each iOS target.
val iosInputs: File = rootDir.parentFile.resolve(".tmp/ios/inputs/kotlin").canonicalFile

kotlin {
    compilerOptions {
        // The bindings declare each Rust object once for shared code and once per platform.
        freeCompilerArgs.add("-Xexpect-actual-classes")
    }

    android {
        namespace = "skeleton.ui"
        compileSdk {
            version =
                release(app("android.compile_sdk").toInt()) {
                    minorApiLevel = app("android.compile_sdk_minor").toInt()
                }
        }
        minSdk = app("android.min_sdk").toInt()
        compilerOptions { jvmTarget = JvmTarget.JVM_17 }
    }

    jvm { compilerOptions { jvmTarget = JvmTarget.JVM_17 } }

    if (iosInputs.isDirectory) {
        listOf(iosArm64(), iosSimulatorArm64()).forEach { target ->
            target.binaries.framework {
                baseName = "SkeletonUI"
                // Nothing to embed or sign.
                isStatic = true
            }
            target.compilations.getByName("main").cinterops.create("core") {
                definitionFile.set(iosInputs.resolve("${target.name}.def"))
                // Where the generated bindings look for the core's C declarations.
                packageName("cinterop")
            }
            target.compilerOptions { optIn.add("kotlinx.cinterop.ExperimentalForeignApi") }
            // Compiled into each target, not into the code the two share.
            // That sees C declarations only after a further step, which
            // would have to be taught about the bindings' own library.
            sourceSets
                .getByName("${target.name}Main")
                .kotlin
                .srcDir(bindings.resolve("nativeMain/kotlin"))
        }
    }

    sourceSets {
        commonMain {
            kotlin.srcDir(bindings.resolve("commonMain/kotlin"))
            kotlin.srcDir(inputs.resolve("glyphs/commonMain/kotlin"))
            dependencies {
                // Whoever shows `App` needs the runtime it is written against.
                api(libs.compose.runtime)
                implementation(libs.compose.foundation)
                implementation(libs.compose.material3)
                implementation(libs.compose.ui)
                implementation(libs.coroutines.core)
                // What the generated bindings are written against.
                implementation(libs.oxikt.runtime)
                implementation(libs.okio)
                implementation(libs.atomicfu)
            }
        }
        androidMain {
            kotlin.srcDir(bindings.resolve("androidMain/kotlin"))
            dependencies {
                // Only the `aar` carries JNA's native half for Android.
                implementation("${libs.jna.get()}@aar")
            }
        }
        jvmMain {
            kotlin.srcDir(bindings.resolve("jvmMain/kotlin"))
            dependencies { implementation(libs.jna) }
        }
        jvmTest { dependencies { implementation(kotlin("test")) } }
    }
}

// The Rust core for the machine running the tests.
val hostLibraries: File = inputs.resolve("host")

tasks.withType<Test>().configureEach {
    systemProperty("jna.library.path", hostLibraries.path)
    // What Skia draws the screens with, from the flake's shell.
    System.getenv("DESKTOP_LIBRARIES")?.let { environment("LD_LIBRARY_PATH", it) }
    System.getenv("DESKTOP_FONTS")?.let { environment("FONTCONFIG_FILE", it) }
    // One process for each device's test class, on a machine with the cores for it.
    maxParallelForks = (Runtime.getRuntime().availableProcessors() / 2).coerceIn(1, 4)
}
