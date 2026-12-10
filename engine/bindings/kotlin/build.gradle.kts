// The sources under src/main are generated: run `engine/bindings/generate kotlin` first.
// It also copies the engine's library into src/main/resources, where the tests load it from.
plugins {
    kotlin("jvm") version "2.4.21"
}

group = "gg.riffletcg"
version = "0.1.0"

repositories {
    mavenCentral()
}

dependencies {
    implementation("net.java.dev.jna:jna:5.17.0")
    testImplementation(kotlin("test"))
    testImplementation("org.jetbrains.kotlinx:kotlinx-serialization-json:1.9.0")
}

kotlin {
    jvmToolchain(21)
}

tasks.test {
    useJUnitPlatform()
    testLogging {
        events("passed", "skipped", "failed")
        exceptionFormat = org.gradle.api.tasks.testing.logging.TestExceptionFormat.FULL
    }
    systemProperty("jna.library.path", layout.projectDirectory.dir("src/main/resources").asFile.path)
    // The engine's folder, which holds the cases, the golden calls, and the files they read.
    systemProperty("riffle.engine", layout.projectDirectory.dir("../..").asFile.path)
}
