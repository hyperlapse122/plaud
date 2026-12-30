import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    id("org.jetbrains.kotlin.jvm") version "2.2.20"
    application
}

val repoRoot = rootProject.layout.projectDirectory.dir("../../../..").asFile.canonicalFile
val generated = repoRoot.resolve("target/verification/renode/kotlin")
val nativeDir = repoRoot.resolve("target/debug")
val nativeName = if (System.getProperty("os.name").lowercase().startsWith("mac")) {
    "libplaud_testing.dylib"
} else {
    "libplaud_testing.so"
}

kotlin {
    compilerOptions { jvmTarget.set(JvmTarget.JVM_17) }
    sourceSets["main"].kotlin.srcDir(generated)
}

java {
    sourceCompatibility = JavaVersion.VERSION_17
    targetCompatibility = JavaVersion.VERSION_17
}

dependencies {
    implementation("net.java.dev.jna:jna:5.18.1")
}

application {
    mainClass.set("dev.h82.plaud.verification.renode.RenodeGattProbeKt")
    applicationName = "renode-gatt-probe"
    applicationDefaultJvmArgs = listOf("-Djna.library.path=$nativeDir")
}

val verifyInputs by tasks.registering {
    doLast {
        check(generated.resolve("dev/h82/plaud/testing/plaud_testing.kt").isFile) {
            "Run scripts/verification/renode/kotlin/build.sh first."
        }
        check(nativeDir.resolve(nativeName).isFile) {
            "Build target/debug/$nativeName with cargo build --locked -p plaud-testing first."
        }
    }
}

tasks.named("compileKotlin").configure { dependsOn(verifyInputs) }
