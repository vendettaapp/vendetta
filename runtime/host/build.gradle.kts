import com.github.jengelman.gradle.plugins.shadow.tasks.ShadowJar

plugins {
    alias(libs.plugins.kotlin.jvm)
    alias(libs.plugins.kotlin.serialization)
    alias(libs.plugins.shadowjar)
}

dependencies {
    implementation(libs.bundles.okhttp)
    implementation(libs.icu4j.charset)
    implementation(libs.quickjs4j)
    implementation(project(":AndroidCompat"))
    implementation(project(":AndroidCompat:Config"))
    compileOnly(libs.android.stubs)
    runtimeOnly(libs.slf4jsimple)
}

// What tries the host inside the app. In a file of its own, which only the app for developing gets.
val check: SourceSet by sourceSets.creating {
    kotlin.srcDir("src/check")
    compileClasspath += sourceSets.main.get().output + sourceSets.main.get().compileClasspath
}
tasks.register<Jar>("checkJar") {
    from(check.output)
    archiveFileName = "check.jar"
    destinationDirectory = rootDir.resolve("out")
}

tasks.jar {
    archiveFileName = "host.jar"
    destinationDirectory = rootDir.resolve("out")
}

// Everything the host needs, in one file. The host itself stays apart and goes first, because it replaces an OkHttp class.
tasks.register<ShadowJar>("libraries") {
    archiveFileName = "libraries.jar"
    destinationDirectory = rootDir.resolve("out")
    configurations = listOf(project.configurations.runtimeClasspath.get())
    dependencies {
        for (unused in listOf(
            "ch.qos.logback", "com.fasterxml.jackson.*", "de.femtopedia.dex2jar", "org.antlr", "com.github.javaparser",
            "org.nanohttpd", "org.ow2.asm", "io.airlift", "org.jogamp.*", "net.java.dev.jna",
        )) exclude(dependency("$unused:.*:.*"))
    }
    exclude(
        "AndroidManifest.xml", "resources.arsc", "res/**", "font/**", "assets/**", "*.png", "native/**", "jni/**",
        "META-INF/maven/**", "META-INF/versions/9/module-info.class", "module-info.class",
    )
    mergeServiceFiles()
}
