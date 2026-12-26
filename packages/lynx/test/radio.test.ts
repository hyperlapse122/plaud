import {
  type NearbyDevice,
  type RadioProblem,
  bytesToBase64,
  concatBytes,
  u16,
  u24,
} from "@hyperlapse122/plaud-protocol";
import { beforeEach, expect, test, vi } from "vite-plus/test";
import { createLynxRadio } from "../src/index.js";
import { FakePhone, NativeFailure } from "./fakePhone.js";

/** Manufacturer data of a registered Note Pro. */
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

let phone: FakePhone;
let devices: NearbyDevice[];
let problems: RadioProblem[];

const settle = () => new Promise<void>((resolve) => setImmediate(resolve));
const scan = () =>
  createLynxRadio(phone).scan(
    (device) => devices.push(device),
    (problem) => problems.push(problem),
  );

beforeEach(() => {
  phone = new FakePhone();
  devices = [];
  problems = [];
});

test("reports only devices with the supported protocol and connects to them", async () => {
  scan();
  await settle();
  phone.emit({ type: "device", id: "other", data: "TAAQBQ==" });
  phone.emit({ type: "device", id: "new protocol", data: advertisement(21) });
  phone.emit({ type: "device", id: "A", data: advertisement(20) });
  await settle();
  expect(devices).toMatchObject([
    { id: "A", serial: "8810000000000001", versionCode: 67585, bound: true },
  ]);
  await devices[0]?.connect();
  expect(phone.calls.at(-1)?.slice(0, 2)).toEqual(["connect", "A"]);
});

test.each([
  ["denied", "bluetoothDenied"],
  ["missing", "bluetoothMissing"],
  ["off", "bluetoothOff"],
] as const)("reports a phone whose Bluetooth is %s", async (state, problem) => {
  phone.state = state;
  scan();
  await settle();
  expect(problems).toEqual([problem]);
  expect(phone.count("startScan")).toBe(0);
});

test("starts when Bluetooth comes on and again after a break", async () => {
  phone.state = "off";
  scan();
  await settle();
  phone.emit({ type: "state", state: "on" });
  phone.emit({ type: "state", state: "on" });
  await settle();
  expect(phone.count("startScan")).toBe(1);
  phone.emit({ type: "state", state: "off" });
  phone.emit({ type: "state", state: "on" });
  await settle();
  expect(phone.count("startScan")).toBe(2);
  expect(problems).toEqual(["bluetoothOff", "bluetoothOff"]);
});

test("reports a scan that cannot run", async () => {
  phone.answers["startScan"] = () => new NativeFailure("failed");
  scan();
  await settle();
  phone.emit({ type: "scanFailed" });
  await settle();
  expect(problems).toEqual(["bluetoothOff", "bluetoothOff"]);
});

test("stops while the permission question is open", async () => {
  const answer = Promise.withResolvers<string>();
  phone.answers["requestAccess"] = () => answer.promise;
  scan()();
  answer.resolve("on");
  await settle();
  expect(phone.count("startScan")).toBe(0);
  expect(problems).toEqual([]);
});

test("keeps the scan of the phone until the last search stops", async () => {
  const stopFirst = scan();
  const stopSecond = scan();
  await settle();
  stopFirst();
  stopFirst();
  await settle();
  expect(phone.count("stopScan")).toBe(0);
  phone.emit({ type: "device", id: "A", data: advertisement(20) });
  await settle();
  expect(devices).toHaveLength(1);
  stopSecond();
  await vi.waitFor(() => expect(phone.count("stopScan")).toBe(1));
});
