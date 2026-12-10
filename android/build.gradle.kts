plugins {
    alias(libs.plugins.android.application) apply false
    alias(libs.plugins.kotlin.jvm) apply false
    alias(libs.plugins.kotlin.compose) apply false
}

/**
 * The string literals of Kotlin source that read as words: two or more letters, a space, and a
 * letter, outside comments. Text a person reads belongs in string resources, where it can be
 * translated; a literal like this in the app's code is that text left behind. A message to the
 * system log, on a line that calls `Log`, is for developers and is left alone.
 */
fun wordedLiterals(source: String): List<String> {
    val found = mutableListOf<String>()
    var at = 0
    while (at < source.length) {
        when {
            source.startsWith("//", at) -> at = source.indexOf('\n', at).let { if (it < 0) source.length else it }
            source.startsWith("/*", at) -> at = source.indexOf("*/", at + 2).let { if (it < 0) source.length else it + 2 }
            source[at] == '\'' -> at = source.indexOf('\'', at + if (source[at + 1] == '\\') 3 else 2) + 1
            source[at] == '"' -> {
                val end = if (source.startsWith("\"\"\"", at)) source.indexOf("\"\"\"", at + 3) + 3 else closingQuote(source, at + 1) + 1
                val literal = source.substring(at, end)
                val line = source.substring(source.lastIndexOf('\n', at) + 1, at)
                if (Regex("[A-Za-z]{2,} [A-Za-z]").containsMatchIn(literal) && "Log." !in line) {
                    found += literal
                }
                at = end
            }
            else -> at++
        }
    }
    return found
}

/** Where a one-line string literal that opens before `from` closes, past escapes and templates. */
fun closingQuote(source: String, from: Int): Int {
    var at = from
    while (source[at] != '"') {
        at += when {
            source[at] == '\\' -> 2
            source.startsWith("\${", at) -> source.indexOf('}', at) - at + 1
            else -> 1
        }
    }
    return at
}

// Every sentence the app shows is a string resource (decision 0031). The check reads the source
// alone, so it runs where no Android SDK is installed; the app's build runs it first.
tasks.register("checkStrings") {
    group = "verification"
    description = "Fails when the app's Kotlin holds a string literal that reads as words."
    val sources = fileTree("app/src/main/kotlin") { include("**/*.kt") }
    inputs.files(sources)
    doLast {
        val found = sources.files.sorted().flatMap { file ->
            wordedLiterals(file.readText()).map { "${file.relativeTo(projectDir)}: $it" }
        }
        if (found.isNotEmpty()) {
            throw GradleException("Text a person reads goes in res/values/strings.xml, not in code:\n" + found.joinToString("\n"))
        }
        logger.lifecycle("No text for people in the app's code (${sources.files.size} files read).")
    }
}
