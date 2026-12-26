import { createLynxRadio } from "@hyperlapse122/plaud-lynx";
import { SimulatedNotePro } from "@hyperlapse122/plaud-protocol/simulator";
import {
  AppModel,
  SIMULATED_SECRETS,
  accountServer,
  simulatorEnvironment,
} from "@plaud/example-core";
import { type HostFiles, hostFiles } from "./host/files";
import { hostSecrets } from "./host/secrets";

/** Holds the time when the simulation began. */
const SIMULATOR_KEY = "simulatorSince";

const phoneSecrets = hostSecrets();
const simulatorSecrets = hostSecrets("simulator.");
const simulatorFiles = hostFiles("library-simulator");

export interface OpenApp {
  readonly model: AppModel;
  readonly files: HostFiles;
  readonly isSimulated: boolean;
}

function phoneApp(): OpenApp {
  const files = hostFiles("library");
  const server = accountServer({
    responseKey: __RESPONSE_KEY__,
    // The model recognizes a missing connection by this word.
    fetch: (url, init) =>
      fetch(url, init).catch((error: unknown) => {
        throw new Error(`network request failed: ${String(error)}`);
      }),
  });
  const model = new AppModel({
    radio: createLynxRadio(NativeModules.PlaudBle),
    secrets: phoneSecrets,
    files,
    ...server,
  });
  return { model, files, isSimulated: false };
}

/** The same start time gives the same sample recordings, so the copies on the phone still belong to them. */
function simulatedDevice(since: number, name: string): SimulatedNotePro {
  let isBuilt = false;
  const device = new SimulatedNotePro({
    now: () => (isBuilt ? Date.now() : since),
    ...(name && { deviceName: name }),
  });
  isBuilt = true;
  return device;
}

/** Opens what was in use when the app ended: the simulator or the real device. */
export async function openApp(): Promise<OpenApp> {
  const since = await phoneSecrets.get(SIMULATOR_KEY);
  if (since === null) return phoneApp();
  const stored = JSON.parse((await simulatorSecrets.get("device")) ?? "{}") as { name?: string };
  const device = simulatedDevice(Number(since), stored.name ?? "");
  const environment = simulatorEnvironment(device, simulatorFiles, simulatorSecrets);
  return { model: new AppModel(environment), files: simulatorFiles, isSimulated: true };
}

export async function enterSimulator(): Promise<void> {
  await simulatorFiles.removeAll();
  for (const [key, value] of Object.entries(SIMULATED_SECRETS)) {
    await simulatorSecrets.set(key, value);
  }
  await phoneSecrets.set(SIMULATOR_KEY, String(Date.now()));
}

export async function leaveSimulator(): Promise<void> {
  await phoneSecrets.remove(SIMULATOR_KEY);
  await simulatorFiles.removeAll();
}
