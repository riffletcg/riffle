import java.util.Properties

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

rootProject.name = "riffle-android"

// The core's Kotlin binding, built from its own folder after `core/bindings/generate kotlin`.
includeBuild("../core/bindings/kotlin")

include(":scan")

// The app needs the Android SDK. Without one, the scan module still builds and is tested on the JVM.
val localProperties = Properties().apply {
    val file = file("local.properties")
    if (file.exists()) {
        file.inputStream().use(::load)
    }
}
if (System.getenv("ANDROID_HOME") != null || localProperties.getProperty("sdk.dir") != null) {
    include(":app")
} else {
    logger.lifecycle("No Android SDK was found (ANDROID_HOME or sdk.dir in local.properties), so only :scan is built.")
}
