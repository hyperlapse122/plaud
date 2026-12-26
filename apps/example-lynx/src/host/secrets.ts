import type { SecretStore } from "@plaud/example-core";
import { callHost } from "./host";

/** Encrypted storage of the phone. The prefix keeps the values of the simulator apart. */
export function hostSecrets(prefix = ""): SecretStore {
  return {
    get: (key) => callHost("getSecret", prefix + key),
    set: (key, value) => callHost("setSecret", prefix + key, value),
    remove: (key) => callHost("removeSecret", prefix + key),
  };
}
