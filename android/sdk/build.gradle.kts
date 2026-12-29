plugins {
    id("com.android.library")
    id("org.jetbrains.kotlin.android")
    id("maven-publish")
}

val generated = rootProject.layout.projectDirectory.dir("../target/dist/android")
android {
    namespace = "dev.h82.plaud"
    compileSdk = 36
    buildToolsVersion = "36.0.0"
    defaultConfig {
        minSdk = 26
        consumerProguardFiles("consumer-rules.pro")
    }
    sourceSets["main"].java.srcDir(generated.dir("kotlin"))
    sourceSets["main"].jniLibs.srcDir(generated.dir("jniLibs"))
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    publishing { singleVariant("release") { withSourcesJar() } }
    testOptions.unitTests.isIncludeAndroidResources = true
}
kotlin { compilerOptions { jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17) } }

dependencies {
    implementation("net.java.dev.jna:jna:5.18.1@aar")
    api("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.10.2")
    testImplementation("junit:junit:4.13.2")
    testImplementation("org.jetbrains.kotlinx:kotlinx-coroutines-test:1.10.2")
    testImplementation("org.mockito:mockito-core:5.20.0")
    testImplementation("org.robolectric:robolectric:4.16.1")
}

val verifyBindings by tasks.registering {
    doLast {
        check(generated.dir("kotlin").asFile.walkTopDown().any { it.extension == "kt" }) {
            "Generate the Android SDK bindings with tools/bindings.py first."
        }
        check(generated.dir("jniLibs").asFile.walkTopDown().any { it.extension == "so" }) {
            "Generate the Android SDK native libraries with tools/bindings.py first."
        }
    }
}
tasks.named("preBuild").configure { dependsOn(verifyBindings) }

publishing {
    publications.register<MavenPublication>("release") {
        groupId = "dev.h82.plaud"
        artifactId = "plaud"
        version = rootProject.extra["sdkVersion"] as String
        afterEvaluate { from(components["release"]) }
    }
    repositories { maven { url = uri(rootProject.layout.buildDirectory.dir("maven")) } }
}
