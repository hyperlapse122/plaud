import { bytesToBase64 } from "@hyperlapse122/plaud-protocol";
import type { BleError, BleManager, Characteristic, Device } from "react-native-ble-plx";
import { afterEach, beforeEach, expect, test, vi } from "vite-plus/test";
import { RnBleCentral } from "../src/central.js";

type Listener = (error: BleError | null, characteristic: Characteristic | null) => void;

function fakeDevice() {
  let listener: Listener | null = null;
  const writes: string[] = [];
  const device = {
    discoverAllServicesAndCharacteristics: async () => device,
    requestMTU: async () => ({ mtu: 247 }),
    writeCharacteristicWithResponseForService: async (...args: string[]) => {
      writes.push(args.join(" "));
    },
    monitorCharacteristicForService: (_service: string, _uuid: string, onValue: Listener) => {
      listener = onValue;
      return { remove: () => (listener = null) };
    },
    cancelConnection: vi.fn(async () => device),
  };
  return {
    device: device as unknown as Device,
    writes,
    cancelConnection: device.cancelConnection,
    notify: (...bytes: number[]) =>
      listener?.(null, { value: bytesToBase64(Uint8Array.from(bytes)) } as Characteristic),
    fail: (error: Error) => listener?.(error as BleError, null),
  };
}

const connectWith = (connectToDevice: BleManager["connectToDevice"]) =>
  new RnBleCentral({ connectToDevice }).connect("device-1");

beforeEach(() => {
  vi.useFakeTimers();
});
afterEach(() => {
  vi.useRealTimers();
});

test("writes, receives and disconnects", async () => {
  const fake = fakeDevice();
  const connection = await connectWith(async () => fake.device);
  await connection.discover();
  expect(await connection.requestMtu?.(512)).toBe(247);
  await connection.writeCharacteristic("service", "write", Uint8Array.of(1, 2, 3));
  expect(fake.writes).toEqual(["service write AQID"]);

  const values: number[][] = [];
  const errors: Error[] = [];
  const unsubscribe = await connection.subscribe(
    "service",
    "notify",
    (data) => values.push([...data]),
    (error) => errors.push(error),
  );
  fake.notify(4, 5);
  fake.fail(new Error("the link is lost"));
  await unsubscribe();
  fake.notify(6);
  expect(values).toEqual([[4, 5]]);
  expect(errors.map((error) => error.message)).toEqual(["the link is lost"]);

  await connection.disconnect();
  expect(fake.cancelConnection).toHaveBeenCalledOnce();
});

test.each([
  { codes: { androidErrorCode: 133, attErrorCode: null }, attempts: 3 },
  { codes: { androidErrorCode: null, attErrorCode: 62 }, attempts: 3 },
  { codes: { androidErrorCode: null, attErrorCode: 8 }, attempts: 1 },
  { codes: { androidErrorCode: null, attErrorCode: null }, attempts: 1 },
])("ends after $attempts attempts with $codes", async ({ codes, attempts }) => {
  const connect = vi.fn(async () => {
    if (connect.mock.calls.length < 3)
      throw Object.assign(new Error("the connection failed"), codes);
    return fakeDevice().device;
  });
  const result = connectWith(connect).then(
    () => "connected",
    () => "failed",
  );
  await vi.runAllTimersAsync();
  expect(await result).toBe(attempts === 3 ? "connected" : "failed");
  expect(connect).toHaveBeenCalledTimes(attempts);
});

test("gives up after six attempts", async () => {
  const connect = vi.fn(() =>
    Promise.reject(Object.assign(new Error("the connection failed"), { androidErrorCode: 133 })),
  );
  const failure = expect(connectWith(connect)).rejects.toThrow("the connection failed");
  await vi.runAllTimersAsync();
  await failure;
  expect(connect).toHaveBeenCalledTimes(6);
});
