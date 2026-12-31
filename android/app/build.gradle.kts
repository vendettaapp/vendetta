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
        versionCode = version.substringBefore('-').split('.').fold(0) { code, part -> code * 1000 + part.toInt() }
        ndk { abiFilters += (findProperty("abis") as String? ?: "arm64-v8a,armeabi-v7a,x86_64").split(',') }
    }
    // Code that scripts/build-android.sh generates or copies, and the part of the extension runtime that both apps share.
    sourceSets["main"].apply {
        kotlin.directories += "generated/kotlin"
        kotlin.directories += "generated/extensions"
        kotlin.directories += "../../runtime/shared"
        jniLibs.directories += "generated/jniLibs"
        assets.directories += "generated/assets"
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
        // Not minified, because extensions find the app's classes, Mihon's and those of libraries by name.
        // Signed with the publishing key if it is configured, see docs/RELEASE.md, and otherwise with the debug key of this computer.
        release { signingConfig = signingConfigs.findByName("publishing") ?: signingConfigs.getByName("debug") }
    }
    buildFeatures { buildConfig = true }
    // Release builds fail if the code uses something that the oldest supported Android doesn't have.
    lint {
        checkOnly += "NewApi"
        fatal += "NewApi"
    }
    // The tests run against the build type that is being built, so that nothing is compiled twice.
    testBuildType = findProperty("tested") as String? ?: "debug"
    testOptions.unitTests {
        isReturnDefaultValues = true
        all { it.useTestNG() }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    packaging {
        // The APK contains the libraries of every ABI. Compressing them makes it a third smaller.
        jniLibs.useLegacyPackaging = true
        resources.excludes += "META-INF/{AL2.0,LGPL2.1,versions/9/OSGI-INF/MANIFEST.MF}"
    }
}

// The core's records are immutable, which Compose can't detect. Declaring them stable lets it skip rows whose series hasn't changed.
composeCompiler { stabilityConfigurationFiles.add(layout.projectDirectory.file("compose-stability.conf")) }

dependencies {
    implementation(platform(libs.compose))
    implementation(libs.foundation)
    implementation(libs.material3)
    implementation(libs.activity)
    implementation(libs.lifecycle)
    implementation(libs.navigation)
    implementation(libs.browser)
    implementation(libs.window)
    implementation(libs.work)
    implementation(libs.coil)
    implementation(libs.coil.okhttp)
    implementation(libs.okhttp)
    implementation(libs.conscrypt)
    implementation(libs.coroutines)
    implementation(libs.bundles.text)
    implementation(libs.bundles.extensions)
    implementation(libs.jna) { artifact { type = "aar" } }
    testImplementation(libs.kotlin.test)
}
