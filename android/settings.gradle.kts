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
        // Only for the JavaScript engine that extensions use.
        maven("https://jitpack.io") { content { includeGroup("com.github.zhanghai.quickjs-java") } }
    }
}
rootProject.name = "Vendetta"
include(":app")
