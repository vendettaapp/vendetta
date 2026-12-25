plugins {
    alias(libs.plugins.android)
    alias(libs.plugins.compose)
}

// The core's crate version is the app's version on every platform.
val version = Regex("""(?m)^version = "(.+)"""").find(rootDir.resolve("../core/Cargo.toml").readText())!!.groupValues[1]

android {
    namespace = "party.cleo.vendetta"
    compileSdk { version = release(37) { minorApiLevel = 2 } }
    buildToolsVersion = "37.0.0"
    ndkVersion = "30.0.16248370"
    defaultConfig {
        applicationId = "party.cleo.vendetta"
        minSdk = 26
        targetSdk = 37
        versionName = version
        versionCode = version.substringBefore('-').split('.').fold(0) { all, part -> all * 1000 + part.toInt() }
        ndk { abiFilters += (findProperty("abis") as String? ?: "arm64-v8a,armeabi-v7a,x86_64").split(',') }
    }
    // What scripts/build-android.sh makes from the core, the plugins and the classes that extensions expect, and what both
    // apps share for running those.
    sourceSets["main"].apply {
        kotlin.directories += "made/kotlin"
        kotlin.directories += "made/extensions"
        kotlin.directories += "../../runtime/shared"
        jniLibs.directories += "made/jniLibs"
        assets.directories += "made/assets"
    }
    System.getenv("VENDETTA_KEYSTORE")?.takeIf { it.isNotEmpty() }?.let { file ->
        signingConfigs.create("publishing") {
            storeFile = File(file)
            storePassword = System.getenv("VENDETTA_KEYSTORE_PASSWORD")
            keyAlias = System.getenv("VENDETTA_KEY_ALIAS") ?: "vendetta"
            keyPassword = System.getenv("VENDETTA_KEY_PASSWORD") ?: storePassword
        }
    }
    buildTypes {
        // Not made smaller, because sources from other packages look for our classes, Mihon's and their libraries' by name.
        // Signed with the key for publishing where there is one, see docs/RELEASE.md, and else with this computer's own.
        release { signingConfig = signingConfigs.findByName("publishing") ?: signingConfigs.getByName("debug") }
    }
    buildFeatures { buildConfig = true }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    packaging {
        // One file is for every kind of phone, and packed libraries make it a third smaller.
        jniLibs.useLegacyPackaging = true
        resources.excludes += "META-INF/{AL2.0,LGPL2.1,versions/9/OSGI-INF/MANIFEST.MF}"
    }
}

dependencies {
    implementation(platform(libs.compose))
    implementation(libs.foundation)
    implementation(libs.material3)
    implementation(libs.activity)
    implementation(libs.lifecycle)
    implementation(libs.navigation)
    implementation(libs.browser)
    implementation(libs.work)
    implementation(libs.coil)
    implementation(libs.coil.okhttp)
    implementation(libs.okhttp)
    implementation(libs.conscrypt)
    implementation(libs.coroutines)
    implementation(libs.bundles.text)
    implementation(libs.bundles.extensions)
    implementation(libs.jna) { artifact { type = "aar" } }
}
