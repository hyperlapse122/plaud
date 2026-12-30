plugins {
    id("com.android.application") version "8.13.2"
    id("org.jetbrains.kotlin.android") version "2.2.20"
}
android {
    namespace = "dev.h82.plaud.consumer"
    compileSdk = 36
    buildToolsVersion = "36.0.0"
    defaultConfig {
        applicationId = "dev.h82.plaud.consumer"
        minSdk = 26
        targetSdk = 36
        providers.gradleProperty("plaudAbi").orNull?.let { ndk.abiFilters.add(it) }
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}
kotlin { compilerOptions { jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17) } }

val plaudVersion = providers.gradleProperty("plaudVersion").orElse("0.4.0").get()
dependencies {
    implementation("dev.h82.plaud:plaud:$plaudVersion")
    debugImplementation("dev.h82.plaud:plaud-testing:$plaudVersion")
    androidTestImplementation("androidx.test.ext:junit:1.3.0")
    androidTestImplementation("androidx.test:runner:1.7.0")
}
