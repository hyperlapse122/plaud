# Third-party software

The checked-in [Gradle wrapper](android/gradle/wrapper/gradle-wrapper.jar) comes from [Gradle 8.13](https://github.com/gradle/gradle/tree/v8.13.0/gradle/wrapper) under the [Apache License 2.0](https://github.com/gradle/gradle/blob/v8.13.0/LICENSE). Its SHA-256 is `81a82aaea5abcc8ff68b3dfcb58b3c3c429378efd98e7433460610fecd7ae45f`. The [distribution properties](android/gradle/wrapper/gradle-wrapper.properties) pin the download and its separate SHA-256.

Rust archives link third-party components. [Cargo.lock](Cargo.lock) records versions, sources and checksums. Run `cargo tree --locked -p plaud-sdk --edges normal` to see production dependencies. Use `cargo metadata --locked --format-version 1` to inspect each crate's license expression or license file. The runtime and generator use Mozilla UniFFI under MPL-2.0. See the [UniFFI sources](https://github.com/mozilla/uniffi-rs) for license terms and source code. The upstream crates remain unmodified.

The Android projects use JNA and AndroidX. Run `android/gradlew -p android :sdk:dependencies :app:dependencies` to inspect the resolved versions. JNA offers LGPL-2.1-or-later or Apache-2.0. See its [upstream licenses](https://github.com/java-native-access/jna/blob/master/LICENSE). The Maven metadata identifies dependencies resolved by the consumer.

Before redistribution, collect all required license texts, notices and source offers for the exact target and dependency graph. Local build checks cover package contents and layout. They do not perform a license audit.

Plaud devices, names, firmware and services belong to their respective owners. The project distributes no manufacturer software. See [NOTICE](NOTICE), [LICENSE](LICENSE) and [LICENSE-DOCS](LICENSE-DOCS).
