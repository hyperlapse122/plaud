pluginManagement {
    repositories { google(); mavenCentral(); gradlePluginPortal() }
}
dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        maven {
            url = uri(providers.gradleProperty("plaudRepository").orElse("../build/maven").get())
            if (url.scheme == "https" && url.host == "maven.pkg.github.com") {
                credentials {
                    username = providers.environmentVariable("GITHUB_ACTOR").orNull
                    password = providers.environmentVariable("GITHUB_TOKEN").orNull
                }
                authentication { create<org.gradle.authentication.http.BasicAuthentication>("basic") }
                content { includeGroup("dev.h82.plaud") }
            }
        }
        google()
        mavenCentral()
    }
}
rootProject.name = "PlaudAndroidConsumer"
