pluginManagement { repositories { gradlePluginPortal(); mavenCentral() } }
dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        maven { url = uri(providers.gradleProperty("plaudRepository").orElse("../build/maven").get()) }
        mavenCentral()
    }
}
rootProject.name = "PlaudHostConsumer"
