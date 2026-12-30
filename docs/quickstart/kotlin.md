# Kotlin quickstart

Build an Android app that opens a Plaud client in an empty directory and checks that it has no saved recorder. The app works offline. It needs no Plaud account and no recorder.

## Prerequisites

- JDK 17 or 21. Gradle 8.13 does not run on JDK 24 or later.
- Android SDK Platform 36 and Build Tools 36.0.0, with `ANDROID_HOME` set to the SDK directory and `adb` on your `PATH`.
- [Gradle](https://gradle.org/install/), to create the project wrapper.
- An Android device with USB debugging or a running Android emulator, with Android 8.0 (API 26) or later.
- A GitHub account.

You do not need the Android NDK or Rust.

## Store a GitHub token

GitHub Packages asks for a token even when the package is public.

1. Create a [classic personal access token](https://github.com/settings/tokens/new?scopes=read:packages) with only the `read:packages` scope. GitHub Packages does not accept fine-grained tokens.
2. Add your GitHub username and the token to `~/.gradle/gradle.properties`. This file is outside the project, so Git cannot commit it.

```properties
plaudPackagesUsername=YOUR_GITHUB_USERNAME
plaudPackagesPassword=YOUR_TOKEN
```

On a CI server, set the environment variables `ORG_GRADLE_PROJECT_plaudPackagesUsername` and `ORG_GRADLE_PROJECT_plaudPackagesPassword` instead.

## Create the project

<!-- run -->
```sh
mkdir plaud-quickstart
cd plaud-quickstart
touch settings.gradle.kts
gradle wrapper --gradle-version 8.13
```

Replace `settings.gradle.kts` with this file. Gradle reads the two properties because their prefix matches the repository name, `plaudPackages`.

<!-- file: settings.gradle.kts -->
```kotlin
import org.gradle.authentication.http.BasicAuthentication

pluginManagement {
    repositories {
        google()
        mavenCentral()
        gradlePluginPortal()
    }
}
dependencyResolutionManagement {
    repositories {
        google()
        mavenCentral()
        maven {
            name = "plaudPackages"
            url = uri("https://maven.pkg.github.com/hyperlapse122/plaud")
            credentials(PasswordCredentials::class)
            authentication { create<BasicAuthentication>("basic") }
            content { includeGroup("dev.h82.plaud") }
        }
    }
}
rootProject.name = "plaud-quickstart"
include(":app")
```

Create `gradle.properties`.

<!-- file: gradle.properties -->
```properties
android.useAndroidX=true
```

Create `app/build.gradle.kts`.

<!-- file: app/build.gradle.kts -->
```kotlin
plugins {
    id("com.android.application") version "8.13.2"
    id("org.jetbrains.kotlin.android") version "2.2.20"
}

android {
    namespace = "com.example.plaudquickstart"
    compileSdk = 36
    defaultConfig {
        applicationId = "com.example.plaudquickstart"
        minSdk = 26
        targetSdk = 36
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

kotlin {
    compilerOptions {
        jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17)
    }
}

dependencies {
    implementation("dev.h82.plaud:plaud:0.4.0")
}
```

Create `app/src/main/AndroidManifest.xml`.

<!-- file: app/src/main/AndroidManifest.xml -->
```xml
<manifest xmlns:android="http://schemas.android.com/apk/res/android">
    <application android:label="Plaud Quickstart">
        <activity android:name=".MainActivity" android:exported="true">
            <intent-filter>
                <action android:name="android.intent.action.MAIN" />
                <category android:name="android.intent.category.LAUNCHER" />
            </intent-filter>
        </activity>
    </application>
</manifest>
```

Create `app/src/main/kotlin/com/example/plaudquickstart/MainActivity.kt`.

<!-- file: app/src/main/kotlin/com/example/plaudquickstart/MainActivity.kt -->
```kotlin
package com.example.plaudquickstart

import android.app.Activity
import android.os.Bundle
import android.util.Log
import android.view.Gravity
import android.widget.TextView
import dev.h82.plaud.PlaudClient

class MainActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val directory = filesDir.resolve("recordings").apply { mkdirs() }
        val message = PlaudClient(directory.absolutePath).use { client ->
            "Plaud SDK loaded. Saved recorder: ${client.savedSerial() ?: "none"}"
        }
        Log.i("PlaudQuickstart", message)
        setContentView(TextView(this).apply {
            text = message
            gravity = Gravity.CENTER
        })
    }
}
```

## Run it

Connect the device or start the emulator, then install and open the app:

<!-- run -->
```sh
./gradlew installDebug
adb shell am start -n com.example.plaudquickstart/.MainActivity
adb logcat -m 1 -s PlaudQuickstart:I
```

The app shows this text, and the last command prints it after the time and the log tag:

<!-- output -->
```text
Plaud SDK loaded. Saved recorder: none
```

If Gradle reports `401 Unauthorized`, check the token scope and the two property names. You can also open the `plaud-quickstart` directory in Android Studio and run the `app` configuration.

To update the SDK, change the version in `app/build.gradle.kts` to a [published release](https://github.com/hyperlapse122/plaud/releases).

## Choose the right package

| Package | Use it for |
| --- | --- |
| `dev.h82.plaud:plaud:0.4.0` | Your app. This AAR is the production SDK and supports `arm64-v8a`, `armeabi-v7a`, `x86`, and `x86_64`. |
| `dev.h82.plaud:plaud-testing:0.4.0` | Android tests and simulation modes that run against a simulated recorder. Do not ship this AAR in your app. |
| `dev.h82.plaud:plaud-host-testing:0.4.0` | JVM tests that start a simulated recorder on your computer. This JAR does not contain the SDK client. The published JAR runs on Apple silicon Macs only. |

## Know the limits of the Kotlin API

- The production SDK runs on Android only. There is no JVM desktop or Kotlin Multiplatform artifact.
- `PlaudClient` methods block and are not `suspend` functions. Call them on `Dispatchers.IO`. The constructor and `savedSerial()` in the example do no network or Bluetooth work.
- There is no `Flow` for download progress or recorder events. Call `progress()` and `poll()` repeatedly.
- `AndroidBle.open` accepts only a `NearbyNotePro` from the current `scan()`. Unlike the Swift `BluetoothRadio`, it cannot reopen a remembered recorder by its identifier. Scan again to reconnect.
- The SDK does not store credentials. Encrypt the bytes from `exportSecrets()` with a key in Android Keystore.

## Connect a recorder

You need a physical Note Pro and [an authorized account](../account.md). Follow [Connect over Bluetooth](../../android/README.md#connect-over-bluetooth) for permissions, discovery, and the connection.
