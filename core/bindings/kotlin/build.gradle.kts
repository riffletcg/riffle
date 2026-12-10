// The sources under src/main are generated: run `core/bindings/generate kotlin` first.
// It also copies the core's library into src/main/resources, where the tests load it from.
plugins {
    kotlin("jvm") version "2.4.21"
}

group = "gg.riffletcg"
// The version is the core's, read from its Cargo manifest so that it is written in one place.
version = file("../Cargo.toml").readLines().first { it.startsWith("version = ") }.substringAfter('"').substringBefore('"')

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
    // The folder that holds the core's contracts; each run writes its results beside it, under target/contracts.
    systemProperty("riffle.core", layout.projectDirectory.dir("../..").asFile.path)
}
