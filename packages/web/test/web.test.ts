import { afterEach, expect, test, vi } from "vite-plus/test";
import {
  GattUuids as U,
  RecordingActiveError,
  TransferAbortedError,
  oggDurationSeconds,
} from "@hyperlapse122/plaud-protocol";
import { SimulatedNotePro } from "@hyperlapse122/plaud-protocol/simulator";
import { WebNotePro, requestNotePro, supportsWebBluetooth } from "../src/index.js";

afterEach(() => {
  vi.unstubAllGlobals();
});

test("the chooser is optional when importing on a server", async () => {
  vi.stubGlobal("navigator", undefined);
  expect(supportsWebBluetooth()).toBe(false);
  await expect(requestNotePro()).rejects.toThrow("Web Bluetooth");
});

function browser() {
  const device = new EventTarget();
  const notify = Object.assign(new EventTarget(), {
    value: new DataView(Uint8Array.of(0, 1, 2, 0).buffer, 1, 2),
    startNotifications: vi.fn(async () => {}),
    stopNotifications: vi.fn(async () => {}),
  });
  const write = {
    properties: { write: true, writeWithoutResponse: true },
    writeValueWithResponse: vi.fn(async (_data: Uint8Array) => {}),
    writeValueWithoutResponse: vi.fn(async () => {}),
  };
  const gatt = {
    connected: true,
    connect: vi.fn(async () => {}),
    disconnect: vi.fn(),
    getPrimaryService: async () => ({
      getCharacteristic: async (id: string) => (id === U.write ? write : notify),
    }),
  };
  const requestDevice = vi.fn(async () => Object.assign(device, { gatt }));
  vi.stubGlobal("navigator", { bluetooth: { requestDevice } });
  return { device, notify, write, gatt, requestDevice };
}

test("notifications respect byte offsets, copy the value and detach on link loss", async () => {
  const { notify, device, requestDevice } = browser();
  const link = await requestNotePro();
  expect(requestDevice).toHaveBeenCalledWith({
    acceptAllDevices: true,
    optionalServices: [U.service],
  });
  await link.discover();
  const receive = vi.fn(),
    lost = vi.fn();
  await link.subscribe(U.service, U.notify, receive, lost);
  notify.dispatchEvent(new Event("characteristicvaluechanged"));
  notify.value.setUint8(0, 8);
  device.dispatchEvent(new Event("gattserverdisconnected"));
  notify.dispatchEvent(new Event("characteristicvaluechanged"));
  expect(receive).toHaveBeenCalledExactlyOnceWith(Uint8Array.of(1, 2));
  expect(lost).toHaveBeenCalledTimes(1);
});
test("a failed write releases the next queued command", async () => {
  const { write, gatt } = browser();
  const link = await requestNotePro();
  await link.discover();
  let reject!: (e: Error) => void;
  write.writeValueWithResponse.mockImplementationOnce(
    () =>
      new Promise<void>((_, fail) => {
        reject = fail;
      }),
  );
  const send = () => link.writeCharacteristic(U.service, U.write, Uint8Array.of(1));
  const first = send(),
    second = send();
  await Promise.resolve();
  expect(write.writeValueWithResponse).toHaveBeenCalledTimes(1);
  reject(new Error("busy"));
  await expect(first).rejects.toThrow("busy");
  await second;
  write.properties.write = false;
  await send();
  expect(write.writeValueWithoutResponse).toHaveBeenCalledTimes(1);
  await link.disconnect();
  expect(gatt.disconnect).toHaveBeenCalledTimes(1);
});

test("a recording can be controlled, listed and downloaded as playable Ogg", async () => {
  const sim = new SimulatedNotePro();
  const client = await WebNotePro.open(sim.connect(), SimulatedNotePro.credentials);
  try {
    const id = await client.start();
    await expect(client.start()).rejects.toBeInstanceOf(RecordingActiveError);
    await expect(client.stop(id + 1)).rejects.toThrow("changed");
    await client.pause(id);
    await client.resume(id);
    await client.stop(id);
    expect((await client.state()).sessionId).toBe(0);
    const file = (await client.listRecordings()).find((item) => item.sessionId === id)!;
    const abort = new AbortController();
    abort.abort();
    await expect(client.download(file, abort.signal)).rejects.toBeInstanceOf(TransferAbortedError);
    const blob = await client.download(file);
    expect(blob.type).toContain("audio/ogg");
    expect(oggDurationSeconds(new Uint8Array(await blob.arrayBuffer()))).toBeGreaterThan(0);
  } finally {
    await client.close();
  }
});

test("cancelling monitoring stops scheduled audio and leaves the recorder running", async () => {
  const sim = new SimulatedNotePro();
  const client = await WebNotePro.open(sim.connect(), SimulatedNotePro.credentials);
  try {
    const recording = (await client.listRecordings())[0]!;
    const id = await client.start();
    const read = client.session.readRecording.bind(client.session);
    const transfer = vi
      .spyOn(client.session, "readRecording")
      .mockImplementation((_entry, start, signal) => read(recording, start, signal));
    const abort = new AbortController();
    const source = {
      connect: vi.fn(),
      disconnect: vi.fn(),
      onended: () => {},
      start: () => abort.abort(),
      stop: vi.fn(() => source.onended()),
    };
    const context = {
      currentTime: 0,
      resume: async () => {},
      decodeAudioData: async () => ({ duration: 1 }),
      createBufferSource: () => source,
    };
    await client.monitor(id, context as unknown as AudioContext, abort.signal);
    expect(transfer).toHaveBeenCalledWith({ sessionId: id, size: 0 }, 0, abort.signal);
    expect(source.stop).toHaveBeenCalledTimes(1);
    expect((await client.state()).sessionId).toBe(id);
    await client.stop(id);
  } finally {
    await client.close();
  }
});
