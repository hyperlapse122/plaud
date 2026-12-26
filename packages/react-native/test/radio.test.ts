import {
  type NearbyDevice,
  type RadioProblem,
  bytesToBase64,
  concatBytes,
  u16,
  u24,
} from "@hyperlapse122/plaud-protocol";
import type { BleManager } from "react-native-ble-plx";
import { beforeEach, expect, test, vi } from "vite-plus/test";
import { createReactNativeRadio } from "../src/radio.js";

const phone = vi.hoisted(() => ({ os: "ios", version: 34, answer: "granted" }));

vi.mock("react-native", () => ({
  Platform: {
    get OS() {
      return phone.os;
    },
    get Version() {
      return phone.version;
    },
  },
  PermissionsAndroid: {
    PERMISSIONS: {
      BLUETOOTH_SCAN: "scan",
      BLUETOOTH_CONNECT: "connect",
      ACCESS_FINE_LOCATION: "location",
    },
    RESULTS: { GRANTED: "granted" },
    requestMultiple: async (names: string[]) => {
      asked.push(...names);
      return Object.fromEntries(names.map((name) => [name, phone.answer]));
    },
  },
}));
vi.mock("react-native-ble-plx", () => ({
  BleManager: class {},
  State: {
    PoweredOff: "PoweredOff",
    PoweredOn: "PoweredOn",
    Unauthorized: "Unauthorized",
    Unsupported: "Unsupported",
  },
}));

const asked: string[] = [];

/** Manufacturer data of a registered Note Pro, as a phone reports it. */
const advertisement = (protocolVersion: number): string =>
  bytesToBase64(
    concatBytes(
      Uint8Array.of(0x5d, 0, 2),
      u16(881),
      Uint8Array.of(4, 0x56),
      u24(67585),
      Uint8Array.of(8, 0x88, 0x10, 0, 0, 0, 0, 0, 1, 2),
      u16(protocolVersion),
      Uint8Array.of(1, 1, 1),
    ),
  );

function scanWith(state: string) {
  type Found = (error: Error | null, device: object | null) => void;
  let found: Found = () => undefined;
  let changeState: (state: string) => void = () => undefined;
  const manager = {
    onStateChange(listener: (state: string) => void) {
      changeState = listener;
      void Promise.resolve().then(() => listener(state));
      return { remove: vi.fn() };
    },
    startDeviceScan: vi.fn(async (_services: null, _options: object, listener: Found) => {
      found = listener;
    }),
    stopDeviceScan: vi.fn(async () => undefined),
  };
  const devices: NearbyDevice[] = [];
  const problems: RadioProblem[] = [];
  const stop = createReactNativeRadio(manager as unknown as BleManager).scan(
    (device) => devices.push(device),
    (problem) => problems.push(problem),
  );
  return {
    manager,
    devices,
    problems,
    stop,
    find: (manufacturerData: string | null) => found(null, { id: "device-1", manufacturerData }),
    fail: () => found(new Error("the scan failed"), null),
    changeState: (next: string) => changeState(next),
  };
}

beforeEach(() => {
  Object.assign(phone, { os: "ios", version: 34, answer: "granted" });
  asked.length = 0;
});

test("reports only devices with the supported protocol, until it is stopped", async () => {
  const scan = scanWith("PoweredOn");
  await vi.waitFor(() => expect(scan.manager.startDeviceScan).toHaveBeenCalledOnce());
  scan.find(null);
  scan.find(advertisement(19));
  scan.find(advertisement(20));
  expect(scan.devices).toMatchObject([
    { id: "device-1", serial: "8810000000000001", versionCode: 67585, bound: true },
  ]);
  scan.stop();
  scan.find(advertisement(20));
  scan.fail();
  expect(scan.devices).toHaveLength(1);
  expect(scan.problems).toEqual([]);
  expect(scan.manager.stopDeviceScan).toHaveBeenCalledOnce();
});

test.each([
  ["PoweredOff", "bluetoothOff"],
  ["Unauthorized", "bluetoothDenied"],
  ["Unsupported", "bluetoothMissing"],
])("explains the state %s", async (state, problem) => {
  const scan = scanWith(state);
  await vi.waitFor(() => expect(scan.problems).toEqual([problem]));
  expect(scan.manager.startDeviceScan).not.toHaveBeenCalled();
});

test("starts when Bluetooth is turned on later", async () => {
  const scan = scanWith("PoweredOff");
  await vi.waitFor(() => expect(scan.problems).toEqual(["bluetoothOff"]));
  scan.changeState("PoweredOn");
  expect(scan.manager.startDeviceScan).toHaveBeenCalledOnce();
});

test("searches again after Bluetooth goes off and on", async () => {
  const scan = scanWith("PoweredOn");
  await vi.waitFor(() => expect(scan.manager.startDeviceScan).toHaveBeenCalledOnce());
  scan.changeState("PoweredOff");
  scan.changeState("PoweredOn");
  scan.changeState("PoweredOn");
  expect(scan.problems).toEqual(["bluetoothOff"]);
  expect(scan.manager.startDeviceScan).toHaveBeenCalledTimes(2);
});

test.each([
  { version: 34, permissions: ["scan", "connect"] },
  { version: 30, permissions: ["location"] },
])("asks Android $version for $permissions", async ({ version, permissions }) => {
  Object.assign(phone, { os: "android", version });
  const scan = scanWith("PoweredOn");
  await vi.waitFor(() => expect(scan.manager.startDeviceScan).toHaveBeenCalledOnce());
  expect(asked).toEqual(permissions);
});

test("does not scan without the permission on Android", async () => {
  Object.assign(phone, { os: "android", answer: "denied" });
  const scan = scanWith("PoweredOn");
  await vi.waitFor(() => expect(scan.problems).toEqual(["bluetoothDenied"]));
  expect(scan.manager.startDeviceScan).not.toHaveBeenCalled();
});
