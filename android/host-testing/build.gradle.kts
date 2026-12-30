plugins {
    id("org.jetbrains.kotlin.jvm")
    id("maven-publish")
    `java-library`
}

val generated = rootProject.layout.projectDirectory.dir("../target/dist/host")
val os = System.getProperty("os.name").lowercase()
val platform = if (os.startsWith("mac")) "darwin" else "linux"
val architecture = when (val machine = System.getProperty("os.arch")) {
    "arm64", "aarch64" -> "aarch64"
    "amd64", "x86_64" -> "x86-64"
    else -> machine
}
val nativeName = if (platform == "darwin") "libplaud_host.dylib" else "libplaud_host.so"
val nativeLibrary = generated.file(nativeName).asFile
kotlin {
    compilerOptions { jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17) }
    sourceSets["main"].kotlin.srcDir(generated.dir("kotlin"))
}
java {
    sourceCompatibility = JavaVersion.VERSION_17
    targetCompatibility = JavaVersion.VERSION_17
    withSourcesJar()
}
dependencies {
    implementation("net.java.dev.jna:jna:5.18.1")
    testImplementation("junit:junit:4.13.2")
}

val verifyBindings by tasks.registering {
    doLast {
        check(os.startsWith("mac") || os.startsWith("linux")) {
            "Generate and package host bindings on macOS or Linux."
        }
        check(generated.dir("kotlin").asFile.walkTopDown().any { it.extension == "kt" } && nativeLibrary.isFile) {
            "Generate the host test bindings and $nativeName with tools/bindings.py first."
        }
    }
}
tasks.named("compileKotlin").configure { dependsOn(verifyBindings) }
tasks.processResources {
    dependsOn(verifyBindings)
    from(nativeLibrary) { into("$platform-$architecture") }
}
tasks.test { testLogging { events("passed", "failed", "skipped") } }

publishing {
    publications.register<MavenPublication>("release") {
        from(components["java"])
        groupId = "dev.h82.plaud"
        artifactId = "plaud-host-testing"
        version = rootProject.extra["sdkVersion"] as String
    }
    repositories { maven { url = uri(rootProject.layout.buildDirectory.dir("maven")) } }
}
