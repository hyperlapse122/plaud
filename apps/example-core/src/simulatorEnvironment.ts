import type { LibraryFiles } from "@hyperlapse122/plaud-protocol/library";
import { SimulatedNotePro } from "@hyperlapse122/plaud-protocol/simulator";
import type { Cloud, Environment, SecretStore } from "./environment";

export const SIMULATED_SERIAL = "8810000000000001";
const SEARCH_DELAY_MS = 600;

export function memorySecrets(values: Record<string, string> = {}): SecretStore {
  const stored = new Map(Object.entries(values));
  return {
    get: async (key) => stored.get(key) ?? null,
    set: async (key, value) => void stored.set(key, value),
    remove: async (key) => void stored.delete(key),
  };
}

const { accountId, serialSignature, publicKeyPem, privateKeyPem } = SimulatedNotePro.credentials;

const SIMULATED_SESSION = {
  accountId,
  accessToken: "simulated",
  apiUrl: "https://simulated.invalid",
};

/** Values that a person has after the first sign-in and the first connection. */
export const SIMULATED_SECRETS: Readonly<Record<string, string>> = {
  account: JSON.stringify(SIMULATED_SESSION),
  publicKey: publicKeyPem,
  privateKey: privateKeyPem,
  device: JSON.stringify({ serial: SIMULATED_SERIAL, signature: serialSignature, name: "" }),
};

function simulatedCloud(): Cloud {
  return {
    getKeyPair: async () => ({ publicKeyPem, privateKeyPem }),
    signSerial: async () => serialSignature,
    isRegistered: async () => true,
    registerDevice: async () => undefined,
    getFirmwareVersion: async (_model, version) => ({
      version,
      versionCode: Number(version.slice(1)),
    }),
  };
}

/** The whole app without a device, a server or Bluetooth. */
export function simulatorEnvironment(
  device: SimulatedNotePro,
  files: LibraryFiles,
  secrets: SecretStore,
): Environment {
  const cloud = simulatedCloud();
  return {
    files,
    secrets,
    radio: {
      scan(onDevice) {
        const timer = setTimeout(
          () =>
            onDevice({
              id: "simulator",
              serial: SIMULATED_SERIAL,
              versionCode: 67585,
              bound: true,
              connect: async () => device.connect(),
            }),
          SEARCH_DELAY_MS,
        );
        return () => clearTimeout(timer);
      },
    },
    signIn: async () => SIMULATED_SESSION,
    cloud: () => cloud,
  };
}
