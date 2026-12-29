pluginManagement {
    repositories { google(); mavenCentral(); gradlePluginPortal() }
}
dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        maven { url = uri(providers.gradleProperty("plaudRepository").orElse("../build/maven").get()) }
        google()
        mavenCentral()
    }
}
rootProject.name = "PlaudAndroidConsumer"
