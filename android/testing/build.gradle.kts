plugins {
    id("com.android.library")
    id("org.jetbrains.kotlin.android")
    id("maven-publish")
}

val generated = rootProject.layout.projectDirectory.dir("../target/dist/testing")
android {
    namespace = "dev.h82.plaud.testing"
    compileSdk = 36
    buildToolsVersion = "36.0.0"
    defaultConfig {
        minSdk = 26
        providers.gradleProperty("plaudAbi").orNull?.let { ndk.abiFilters.add(it) }
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        consumerProguardFiles("consumer-rules.pro")
    }
    sourceSets["main"].java.srcDir(generated.dir("kotlin"))
    sourceSets["main"].jniLibs.srcDir(generated.dir("jniLibs"))
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    publishing { singleVariant("release") { withSourcesJar() } }
}
kotlin { compilerOptions { jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17) } }

dependencies {
    api(project(":sdk"))
    implementation("net.java.dev.jna:jna:5.18.1@aar")
    androidTestImplementation("androidx.test.ext:junit:1.3.0")
    androidTestImplementation("androidx.test:runner:1.7.0")
}

val verifyBindings by tasks.registering {
    doLast {
        check(generated.dir("kotlin").asFile.walkTopDown().any { it.extension == "kt" }) {
            "Generate the Android test bindings with tools/bindings.py first."
        }
        check(generated.dir("jniLibs").asFile.walkTopDown().any { it.extension == "so" }) {
            "Generate the Android test native libraries with tools/bindings.py first."
        }
    }
}
tasks.named("preBuild").configure { dependsOn(verifyBindings) }

publishing {
    publications.register<MavenPublication>("release") {
        groupId = "dev.h82.plaud"
        artifactId = "plaud-testing"
        version = rootProject.extra["sdkVersion"] as String
        afterEvaluate { from(components["release"]) }
    }
    repositories { maven { url = uri(rootProject.layout.buildDirectory.dir("maven")) } }
}
