plugins { kotlin("jvm") version "2.2.20" }

kotlin { compilerOptions { jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17) } }
java {
    sourceCompatibility = JavaVersion.VERSION_17
    targetCompatibility = JavaVersion.VERSION_17
}

val plaudVersion = providers.gradleProperty("plaudVersion").orElse("0.3.0").get()
dependencies {
    testImplementation("dev.h82.plaud:plaud-host-testing:$plaudVersion")
    testImplementation("junit:junit:4.13.2")
}

tasks.test { testLogging { events("passed", "failed", "skipped") } }
