// The Android app: the screens, the camera, and the text reader. Everything else is :scan.
plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
}

android {
    namespace = "com.riffletcg.riffle"
    compileSdk {
        version = release(37) { minorApiLevel = 2 }
    }

    defaultConfig {
        applicationId = "com.riffletcg.riffle"
        minSdk = 29
        targetSdk = 36
        versionCode = 1
        versionName = "0.1.0"
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_21
        targetCompatibility = JavaVersion.VERSION_21
    }

    buildFeatures {
        compose = true
    }

    packaging {
        // The binding's jar carries the core built for a Mac, for its tests; the app has its own
        // libraries in src/main/jniLibs, built by scripts/build-core.
        resources.excludes += "**/*.dylib"
    }
}

dependencies {
    implementation(project(":scan")) {
        // The binding reaches the core through JNA, whose Android build is an AAR.
        exclude(group = "net.java.dev.jna")
    }
    implementation(libs.jna) { artifact { type = "aar" } }
    implementation(platform(libs.compose.bom))
    implementation(libs.compose.ui)
    implementation(libs.compose.material3)
    implementation(libs.compose.icons)
    implementation(libs.activity.compose)
    implementation(libs.camera.camera2)
    implementation(libs.camera.lifecycle)
    implementation(libs.camera.compose)
    implementation(libs.mlkit.text)
    implementation(libs.coroutines)

    androidTestImplementation(libs.test.runner)
    androidTestImplementation(libs.test.junit)
}
