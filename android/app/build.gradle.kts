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

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            // Signing for a store is the owner's upload key; without one the release build is unsigned.
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_21
        targetCompatibility = JavaVersion.VERSION_21
    }

    buildFeatures {
        compose = true
        // The About screen shows the version from BuildConfig.
        buildConfig = true
    }

    packaging {
        // The binding's jar carries the core built for the computer that generated it, a .dylib on
        // a Mac and a .so on Linux, for its tests. The app has its own libraries in jniLibs, built
        // by scripts/build-core, so neither is packed as a Java resource.
        resources.excludes += setOf("**/*.dylib", "**/*.so", "/META-INF/{AL2.0,LGPL2.1}")
    }

    lint {
        warningsAsErrors = true
        abortOnError = true
        checkReleaseBuilds = true
        // These say a newer version exists, which changes with the day the check runs, not with the code.
        disable += setOf("GradleDependency", "NewerVersionAvailable", "AndroidGradlePluginVersion", "OldTargetApi")
        lintConfig = file("lint.xml")
    }
}

// Text a person reads is in string resources; the root project's check finds any left in code.
tasks.matching { it.name == "preBuild" }.configureEach {
    dependsOn(rootProject.tasks.named("checkStrings"))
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
    implementation(libs.androidx.core)
    implementation(libs.lifecycle.runtime.compose)
    implementation(libs.lifecycle.viewmodel.compose)
    implementation(libs.splashscreen)
    implementation(libs.camera.camera2)
    implementation(libs.camera.lifecycle)
    implementation(libs.camera.compose)
    implementation(libs.mlkit.text)
    implementation(libs.coroutines)

    androidTestImplementation(platform(libs.compose.bom))
    androidTestImplementation(libs.compose.test)
    androidTestImplementation(libs.compose.test.accessibility)
    androidTestImplementation(libs.test.core)
    androidTestImplementation(libs.test.runner)
    androidTestImplementation(libs.test.junit)
    androidTestImplementation(libs.test.espresso.intents)
}
