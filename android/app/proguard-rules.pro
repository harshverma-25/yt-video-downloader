# NewPipeExtractor Rhino JS engine rules
-keep class org.mozilla.javascript.** { *; }
-keep class org.mozilla.classfile.ClassFileWriter
-dontwarn org.mozilla.javascript.tools.**
-dontwarn org.schabi.newpipe.extractor.**
-dontwarn jdk.dynalink.**
-dontwarn java.lang.invoke.CallSite
-dontwarn java.lang.invoke.MethodHandles$Lookup
-dontwarn java.beans.**
-dontwarn javax.script.**

