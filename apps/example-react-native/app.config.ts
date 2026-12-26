import { parseEnv } from "node:util";
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import type { ExpoConfig } from "expo/config";

const localEnvironment = join(__dirname, "../../.env.local");
const responseKey =
  process.env.PLAUD_RESPONSE_KEY ??
  (existsSync(localEnvironment)
    ? parseEnv(readFileSync(localEnvironment, "utf8")).PLAUD_RESPONSE_KEY
    : undefined);

const config: ExpoConfig = {
  name: "Plaud Example",
  slug: "plaud-example",
  version: "0.0.0",
  scheme: "plaudexample",
  platforms: ["ios", "android"],
  orientation: "default",
  userInterfaceStyle: "automatic",
  // Without a key, the app can use only the simulated device.
  extra: { responseKey },
  ios: {
    bundleIdentifier: "dev.h82.plaud.example",
    supportsTablet: true,
    config: { usesNonExemptEncryption: false },
    infoPlist: { CFBundleAllowMixedLocalizations: true, CFBundleLocalizations: ["en", "ko"] },
  },
  android: {
    package: "dev.h82.plaud.example",
    allowBackup: false,
    blockedPermissions: ["android.permission.RECORD_AUDIO"],
  },
  locales: { en: "./locales/en.json", ko: "./locales/ko.json" },
  experiments: { typedRoutes: true },
  plugins: [
    "expo-router",
    [
      "react-native-ble-plx",
      {
        isBackgroundEnabled: true,
        neverForLocation: true,
        modes: ["central"],
        bluetoothAlwaysPermission: "The app uses Bluetooth to connect to your Plaud Note Pro.",
      },
    ],
    ["expo-audio", { microphonePermission: false, recordAudioAndroid: false }],
    ["expo-secure-store", { faceIDPermission: false }],
    "expo-sharing",
    "expo-localization",
    "expo-status-bar",
    "expo-splash-screen",
    "expo-asset",
    "expo-font",
  ],
};

export default config;
