// The scan flow with no Android in it: fingerprinting by the index's method, reading printed
// text, asking the core to decide, and keeping lots in the core's local database. Its tests
// run on the JVM against the core built for this computer.
plugins {
    alias(libs.plugins.kotlin.jvm)
}

dependencies {
    api("gg.riffletcg:riffle-core")
    implementation(libs.coroutines)
    implementation(libs.serialization.json)
    testImplementation(kotlin("test"))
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
    val binding = rootProject.layout.projectDirectory.dir("../core/bindings/kotlin")
    systemProperty("jna.library.path", binding.dir("src/main/resources").asFile.path)
}
