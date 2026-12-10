# The core is reached through UniFFI's generated binding over JNA, which finds its classes, fields,
# and callbacks by name at run time. Renaming or removing any of them breaks the first core call.
-keep class com.sun.jna.** { *; }
-keep class * implements com.sun.jna.** { *; }
-keep class uniffi.** { *; }
-dontwarn java.awt.**
