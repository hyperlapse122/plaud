import { expoFiles } from "@hyperlapse122/plaud-react-native/expo-files";
import { createReactNativeRadio } from "@hyperlapse122/plaud-react-native";
import { type Environment, type SecretStore, accountServer } from "@plaud/example-core";
import Constants from "expo-constants";
import { Directory, Paths } from "expo-file-system";
import * as SecureStore from "expo-secure-store";

/** The keys must open while the phone is locked, because a download can go on then. */
const KEYCHAIN = { keychainAccessible: SecureStore.AFTER_FIRST_UNLOCK_THIS_DEVICE_ONLY };
const secrets: SecretStore = {
  get: (key) => SecureStore.getItemAsync(key, KEYCHAIN),
  set: (key, value) => SecureStore.setItemAsync(key, value, KEYCHAIN),
  remove: (key) => SecureStore.deleteItemAsync(key, KEYCHAIN),
};

export const libraryFiles = () => expoFiles(new Directory(Paths.document, "library"));

export function phoneEnvironment(): Environment {
  return {
    radio: createReactNativeRadio(),
    secrets,
    files: libraryFiles(),
    ...accountServer({ responseKey: Constants.expoConfig?.extra?.responseKey }),
  };
}
