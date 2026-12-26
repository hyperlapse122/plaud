import { afterEach, beforeEach, expect, test, vi } from "vite-plus/test";
import { LynxBleCentral } from "../src/index.js";
import { FakePhone, NativeFailure } from "./fakePhone.js";

const SERVICE = "00001910-0000-1000-8000-00805f9b34fb";
const NOTIFY = "00002bb0-0000-1000-8000-00805f9b34fb";
const WRITE = "00002bb1-0000-1000-8000-00805f9b34fb";

let phone: FakePhone;
const settle = () => vi.advanceTimersByTimeAsync(0);

beforeEach(() => {
  vi.useFakeTimers();
  phone = new FakePhone();
});
afterEach(() => vi.useRealTimers());

test("passes writes and notifications through", async () => {
  const connection = await new LynxBleCentral(phone).connect("A");
  await connection.discover();
  expect(await connection.requestMtu?.(512)).toBe(512);
  const values: Uint8Array[] = [];
  const unsubscribe = await connection.subscribe(SERVICE, NOTIFY, (data) => values.push(data));
  await connection.writeCharacteristic(SERVICE, WRITE, Uint8Array.of(1, 2, 255));
  expect(phone.calls.at(-1)).toEqual(["write", "A", SERVICE, WRITE, "AQL/"]);

  phone.emit({ type: "value", subscription: phone.subscription, data: "AwQ=" });
  phone.emit({ type: "value", subscription: phone.subscription + 1, data: "BQ==" });
  await settle();
  expect(values).toEqual([Uint8Array.of(3, 4)]);

  await unsubscribe();
  phone.emit({ type: "value", subscription: phone.subscription, data: "BQ==" });
  await settle();
  expect(values).toHaveLength(1);
});

test("offers no MTU request where the system chooses the size", async () => {
  phone.answers["connect"] = () => ({ canRequestMtu: false });
  expect(await new LynxBleCentral(phone).connect("A")).toHaveProperty("requestMtu", undefined);
});

test("starts an operation after the one before it", async () => {
  const connection = await new LynxBleCentral(phone).connect("A");
  const { promise, resolve } = Promise.withResolvers<void>();
  phone.answers["write"] = () => promise;
  const first = connection.writeCharacteristic(SERVICE, WRITE, Uint8Array.of(1));
  const second = connection.writeCharacteristic(SERVICE, WRITE, Uint8Array.of(2));
  await settle();
  expect(phone.count("write")).toBe(1);
  resolve();
  await Promise.all([first, second]);
  expect(phone.count("write")).toBe(2);
});

test("goes on after a failed operation", async () => {
  const connection = await new LynxBleCentral(phone).connect("A");
  phone.answers["write"] = () => new NativeFailure("busy", 14);
  await expect(connection.writeCharacteristic(SERVICE, WRITE, Uint8Array.of(1))).rejects.toThrow(
    "busy",
  );
  await connection.discover();
});

test.each([133, 147, 62])("tries again after status %i", async (status) => {
  phone.answers["connect"] = () =>
    phone.count("connect") < 3 ? new NativeFailure("failed", status) : { canRequestMtu: true };
  const connecting = new LynxBleCentral(phone).connect("A");
  await vi.advanceTimersByTimeAsync(2 * 400);
  await connecting;
  expect(phone.count("connect")).toBe(3);
});

test("gives up after six attempts", async () => {
  phone.answers["connect"] = () => new NativeFailure("failed", 133);
  const failure = expect(new LynxBleCentral(phone).connect("A")).rejects.toThrow("failed");
  await vi.advanceTimersByTimeAsync(10_000);
  await failure;
  expect(phone.count("connect")).toBe(6);
});

test("does not repeat other failures", async () => {
  phone.answers["connect"] = () => new NativeFailure("The connection attempt took too long");
  await expect(new LynxBleCentral(phone).connect("A")).rejects.toThrow("too long");
  expect(phone.count("connect")).toBe(1);
});

test("reports a lost connection once", async () => {
  const connection = await new LynxBleCentral(phone).connect("A");
  const errors: string[] = [];
  const unsubscribe = await connection.subscribe(
    SERVICE,
    NOTIFY,
    () => undefined,
    (error) => errors.push(error.message),
  );
  phone.emit({ type: "disconnected", id: "B", error: "other device" });
  phone.emit({ type: "disconnected", id: "A", error: "out of range" });
  phone.emit({ type: "disconnected", id: "A", error: "again" });
  await settle();
  expect(errors).toEqual(["out of range"]);

  await expect(connection.discover()).rejects.toThrow("out of range");
  await expect(connection.subscribe(SERVICE, NOTIFY, () => undefined)).rejects.toThrow(
    "out of range",
  );
  await unsubscribe();
  await connection.disconnect();
  expect(phone.count("disconnect")).toBe(0);
});

test("stays quiet after an own disconnect", async () => {
  const connection = await new LynxBleCentral(phone).connect("A");
  const onError = vi.fn();
  await connection.subscribe(SERVICE, NOTIFY, () => undefined, onError);
  await connection.disconnect();
  phone.emit({ type: "disconnected", id: "A", error: "late" });
  await settle();
  expect(onError).not.toHaveBeenCalled();
  await expect(connection.discover()).rejects.toThrow("closed");
});

test("explains a missing native module", () => {
  expect(() => new LynxBleCentral(undefined)).toThrow("Register it in the host app");
});

test("a connection from the callback of a lost one does not end with it", async () => {
  const central = new LynxBleCentral(phone);
  const first = await central.connect("A");
  let second: ReturnType<typeof central.connect> | undefined;
  await first.subscribe(
    SERVICE,
    NOTIFY,
    () => undefined,
    () => {
      second = central.connect("A");
    },
  );
  phone.emit({ type: "disconnected", id: "A", error: "out of range" });
  await settle();
  await (await second!).discover();
  expect(phone.count("discover")).toBe(1);
});

test("events go on after a callback that throws", async () => {
  const report = vi.spyOn(console, "error").mockImplementation(() => undefined);
  const connection = await new LynxBleCentral(phone).connect("A");
  const onValue = vi.fn(() => {
    throw new Error("a mistake in the app");
  });
  await connection.subscribe(SERVICE, NOTIFY, onValue);
  phone.emit({ type: "value", subscription: phone.subscription, data: "AwQ=" });
  await settle();
  phone.emit({ type: "value", subscription: phone.subscription, data: "AwQ=" });
  await settle();
  expect(onValue).toHaveBeenCalledTimes(2);
  expect(report).toHaveBeenCalledTimes(2);
  report.mockRestore();
});
