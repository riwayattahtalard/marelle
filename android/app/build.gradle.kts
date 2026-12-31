import java.util.Properties

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.compose.compiler)
    alias(libs.plugins.kotlin.serialization)
    alias(libs.plugins.roborazzi)
}

// The app's own number, apart from the PC's: both move at their own pace.
val appVersion = "0.1.0"

/** `major.minor.patch` as the growing number Android compares. */
fun codeOf(version: String): Int {
    val (major, minor, patch) = version.split(".").map(String::toInt)
    return major * 10_000 + minor * 100 + patch
}

// The key never enters the repository. Without it a release stays unsigned.
val signing = Properties().apply {
    val file = File(System.getProperty("user.home"), ".marelle/android-signing.properties")
    if (file.exists()) file.inputStream().use(::load)
}

android {
    namespace = "io.github.riwayattahtalard.marelle"
    compileSdk {
        version = release(37) { minorApiLevel = 2 }
    }

    defaultConfig {
        applicationId = "io.github.riwayattahtalard.marelle"
        minSdk = 28
        targetSdk = 37
        versionCode = codeOf(appVersion)
        versionName = appVersion
    }

    signingConfigs {
        if (signing.isNotEmpty()) {
            create("release") {
                storeFile = file(signing.getProperty("storeFile"))
                storePassword = signing.getProperty("storePassword")
                keyAlias = signing.getProperty("keyAlias")
                keyPassword = signing.getProperty("storePassword")
            }
        }
    }

    buildTypes {
        debug {
            // Beside the released app, never over it
            applicationIdSuffix = ".debug"
        }
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"))
            signingConfig = signingConfigs.findByName("release")
        }
    }

    buildFeatures.buildConfig = true

    androidResources {
        generateLocaleConfig = true
        localeFilters += listOf("en", "fr")
    }

    lint {
        warningsAsErrors = true
        // New versions are taken on purpose, not because a build noticed them
        disable += setOf("GradleDependency", "NewerVersionAvailable", "AndroidGradlePluginVersion", "OldTargetApi")
    }

    testOptions.unitTests {
        isIncludeAndroidResources = true
        all {
            it.maxParallelForks = 3
            // The tests start a real server, with an empty data folder
            it.inputs.dir(rootDir.resolve("../server/src"))
            it.systemProperty("marelle.server", projectDir.resolve("src/test/server/server.ts").path)
        }
    }
}

dependencies {
    implementation(project(":design"))
    implementation(libs.activity.compose)
    implementation(libs.camera.camera2)
    implementation(libs.camera.lifecycle)
    implementation(libs.camera.view)
    implementation(libs.coil.compose)
    implementation(libs.coil.network)
    implementation(libs.coroutines.android)
    implementation(libs.lifecycle.compose)
    implementation(libs.okhttp)
    implementation(libs.serialization.json)
    implementation(libs.work)
    implementation(libs.zxing)

    testImplementation(platform(libs.compose.bom))
    testImplementation(libs.junit)
    testImplementation(libs.robolectric)
    testImplementation(libs.roborazzi)
    testImplementation(libs.roborazzi.compose)
    testImplementation(libs.compose.ui.test.junit4)
    testImplementation(libs.work.testing)
    debugImplementation(platform(libs.compose.bom))
    debugImplementation(libs.compose.ui.test.manifest)
}
