import { afterEach, describe, expect, it, vi } from "vite-plus/test";
import {
  AccountRejectedError,
  DeviceCommands,
  DisconnectedError,
  GattUuids,
  KeyFrame,
  NoteProSession,
  Setting,
  TransferAbortedError,
  buildSignaturePackets,
  checkOgg,
  liveOgg,
  oggDurationSeconds,
  readNoteProAdvertisement,
  readU16,
} from "../src/index.js";
import { rsaDecryptor } from "../src/library/index.js";
import {
  SimulatedNotePro,
  type SimulatedNoteProOptions,
  StartRefusal,
} from "../src/simulator/index.js";

const { credentials } = SimulatedNotePro;

const open = (device: SimulatedNotePro): Promise<NoteProSession> =>
  NoteProSession.open(device.connect(), credentials);

/** A device whose clock only moves with `advance`. */
function withClock(options: SimulatedNoteProOptions = {}) {
  let time = 1_800_000_000_000;
  return {
    device: new SimulatedNotePro({ recordingSeconds: [], now: () => time, ...options }),
    advance: (seconds: number) => void (time += seconds * 1000),
  };
}

afterEach(() => vi.useRealTimers());

describe("the advertisement of a simulated device", () => {
  it("stops while a phone is connected", async () => {
    const device = new SimulatedNotePro({ serial: "8830000000000002", projectCode: 883 });
    expect(readNoteProAdvertisement(device.advertisement()!)).toEqual({
      serial: "8830000000000002",
      projectCode: 883,
      versionCode: 67585,
      protocolVersion: 20,
      bound: true,
    });
    const link = device.connect();
    expect(device.advertisement()).toBeNull();
    await link.disconnect();
    expect(device.advertisement()).not.toBeNull();
  });

  it("rejects a wrong serial number at the start", () => {
    expect(() => new SimulatedNotePro({ serial: "1" })).toThrow(RangeError);
  });
});

it("belongs to the first account that connects", async () => {
  const device = new SimulatedNotePro({ bound: false });
  const isBound = () => readNoteProAdvertisement(device.advertisement()!)?.bound;
  expect(isBound()).toBe(false);
  await (await open(device)).close();
  expect(isBound()).toBe(true);

  vi.useFakeTimers();
  const other = NoteProSession.open(device.connect(), { ...credentials, accountId: "other" });
  const rejected = expect(other).rejects.toBeInstanceOf(AccountRejectedError);
  await vi.advanceTimersByTimeAsync(5000);
  await rejected;
});

it("answers the signature with the session keys when it knows the public key", async () => {
  const device = new SimulatedNotePro({ knownPublicKeyPem: credentials.publicKeyPem });
  const link = device.connect();
  const types: number[] = [];
  await link.subscribe(GattUuids.service, GattUuids.notify, (data) => types.push(readU16(data, 0)));
  for (const packet of buildSignaturePackets(credentials.serialSignature))
    await link.writeCharacteristic(GattUuids.service, GattUuids.write, packet);
  expect(new Set(types)).toEqual(new Set([KeyFrame.KEYS]));
  await link.disconnect();

  const session = await open(device);
  expect((await session.call(DeviceCommands.getBattery, [])).level).toBe(82);
  await session.close();
});

it("reports the battery and the charger, also without a request", async () => {
  const device = new SimulatedNotePro({ charging: true });
  const session = await open(device);
  expect(await session.call(DeviceCommands.getBattery, [])).toEqual({ charging: true, level: 82 });
  const pushes: unknown[] = [];
  session.onPush((frame) => pushes.push(DeviceCommands.getBattery.parse(frame)));
  device.setBattery(15);
  device.setBattery(15);
  device.setCharging(false);
  expect(pushes).toEqual([
    { charging: true, level: 15 },
    { charging: false, level: 15 },
  ]);
  await session.close();
});

it("pauses and resumes on the device", async () => {
  const device = new SimulatedNotePro();
  const session = await open(device);
  const pushes: number[] = [];
  session.onPush((frame) => pushes.push(readU16(frame, 1)));
  device.pause();
  device.pressRecord();
  device.resume();
  device.pause();
  expect(device.recording?.state).toBe("paused");
  device.resume();
  expect(device.recording?.state).toBe("recording");
  expect(pushes).toEqual([20, 21, 22]);
  await session.close();
});

it.each(Object.values(StartRefusal))("refuses to record with status %i", async (status) => {
  const device = new SimulatedNotePro();
  const session = await open(device);
  device.startRefusal = status;
  expect((await session.call(DeviceCommands.startRecording, [])).status).toBe(status);
  expect(device.recording).toBeNull();

  device.startRefusal = null;
  const { sessionId } = await session.call(DeviceCommands.startRecording, []);
  await session.call(DeviceCommands.pauseRecording, [sessionId]);
  device.startRefusal = status;
  expect((await session.call(DeviceCommands.resumeRecording, [sessionId])).status).toBe(status);
  expect(device.recording?.state).toBe("paused");
  await session.close();
});

describe("deadlines", () => {
  const silentLink = async (device: SimulatedNotePro) => {
    const link = device.connect();
    const lost = vi.fn();
    await link.subscribe(GattUuids.service, GattUuids.notify, () => undefined, lost);
    return lost;
  };

  it("drops a phone that names no account in time, only when asked to", async () => {
    vi.useFakeTimers();
    const lost = await silentLink(new SimulatedNotePro({ deadlines: { handshakeMs: 15_000 } }));
    const kept = await silentLink(new SimulatedNotePro());
    await vi.advanceTimersByTimeAsync(14_999);
    expect(lost).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    expect(lost).toHaveBeenCalledOnce();
    await vi.advanceTimersByTimeAsync(60_000);
    expect(kept).not.toHaveBeenCalled();
  });

  it("drops a phone that leaves event 138 without an answer", async () => {
    vi.useFakeTimers();
    const device = new SimulatedNotePro({ deadlines: { handshakeMs: 15_000, answerMs: 1000 } });
    const answering = await open(device);
    await vi.advanceTimersByTimeAsync(60_000);
    expect(answering.isClosed).toBe(false);
    await answering.close();

    const link = device.connect();
    const write = link.writeCharacteristic.bind(link);
    let writes = 0;
    // The signature, the public key and the account come first. The answer to event 138 follows.
    link.writeCharacteristic = async (...args) => {
      writes++;
      if (args[2].length !== 2 + 3 + 4 + 16) await write(...args);
    };
    const silent = await NoteProSession.open(link, credentials);
    await vi.advanceTimersByTimeAsync(1000);
    expect(writes).toBeGreaterThan(0);
    expect(silent.isClosed).toBe(true);
  });
});

it("forgets Find My and restarts, and keeps the active recording", async () => {
  const { device, advance } = withClock();
  const session = await open(device);
  await session.call(DeviceCommands.writeSetting, [Setting.FIND_MY, 2]);
  const { sessionId } = await session.call(DeviceCommands.startRecording, []);
  advance(3);
  await session.send(DeviceCommands.resetFindMy);
  expect(session.isClosed).toBe(true);

  const next = await open(device);
  expect((await next.call(DeviceCommands.readSetting, [Setting.FIND_MY])).value).toBe(0);
  expect((await next.listRecordings()).map((entry) => entry.sessionId)).toEqual([sessionId]);
  await next.close();
});

describe("a transfer of the active recording", () => {
  it("follows the recording, and the finished file starts with the same bytes", async () => {
    const { device, advance } = withClock();
    const session = await open(device);
    const { sessionId } = await session.call(DeviceCommands.startRecording, []);
    const sent: Uint8Array[] = [];
    async function* chunks() {
      for await (const chunk of session.readRecording({ sessionId, size: 0 })) {
        sent.push(chunk.data);
        yield chunk;
      }
    }
    advance(2.5);
    const live = liveOgg(chunks(), credentials.privateKeyPem);
    const seconds: number[] = [];
    const next = async () => {
      const { value } = await live.next();
      checkOgg(value as Uint8Array);
      seconds.push(oggDurationSeconds(value as Uint8Array));
    };
    await next();
    await next();
    advance(40);
    for (let count = 0; count < 40; count++) await next();
    expect(seconds).toEqual(Array.from({ length: 42 }, () => 1));

    advance(0.5);
    device.pressRecord();
    await expect(live.next()).rejects.toBeInstanceOf(TransferAbortedError);
    const file = Buffer.from(device.file(sessionId)!);
    const prefix = Buffer.concat(sent);
    expect(prefix.length).toBeGreaterThan(42 * 1500);
    expect(file.subarray(0, prefix.length).equals(prefix)).toBe(true);
    expect(oggDurationSeconds(rsaDecryptor(credentials.privateKeyPem)(file))).toBe(43);
    await session.close();
  });

  it("keeps back the page that can be the last one of the file", async () => {
    const { device, advance } = withClock();
    const session = await open(device);
    const { sessionId } = await session.call(DeviceCommands.startRecording, []);
    // Exactly three pages, and the file marks its last page.
    advance(3);
    const live = liveOgg(session.readRecording({ sessionId, size: 0 }), credentials.privateKeyPem);
    await live.next();
    await live.next();
    device.pressRecord();
    await expect(live.next()).rejects.toBeInstanceOf(TransferAbortedError);
    await session.close();
  });

  it("ends at a pause", async () => {
    const { device } = withClock();
    const session = await open(device);
    const { sessionId } = await session.call(DeviceCommands.startRecording, []);
    const reading = (async () => {
      for await (const chunk of session.readRecording({ sessionId, size: 0 }))
        if (chunk.offset === 0) device.pause();
    })();
    await expect(reading).rejects.toBeInstanceOf(TransferAbortedError);
    await session.close();
  });

  it("ends with the link, and the recording goes on", async () => {
    const { device } = withClock();
    const session = await open(device);
    const { sessionId } = await session.call(DeviceCommands.startRecording, []);
    const reading = (async () => {
      for await (const chunk of session.readRecording({ sessionId, size: 0 }))
        if (chunk.offset === 0) device.dropLink();
    })();
    await expect(reading).rejects.toBeInstanceOf(DisconnectedError);
    expect(device.recording).toMatchObject({ sessionId, state: "recording" });
  });
});

it("reports what happens without keys or account ids", async () => {
  const events: { readonly kind: string }[] = [];
  const device = new SimulatedNotePro({ onEvent: (event) => events.push(event) });
  const session = await open(device);
  device.pressRecord();
  await session.close();
  expect(events[0]).toEqual({ kind: "connected" });
  expect(events).toContainEqual({ kind: "command", id: 1, length: 35 });
  expect(events).toContainEqual({ kind: "push", id: 1, length: 13 });
  expect(events).toContainEqual({
    kind: "recording",
    state: "recording",
    sessionId: device.recording?.sessionId,
  });
  expect(events.at(-1)).toEqual({ kind: "disconnected", reason: "the phone disconnected" });
  expect(JSON.stringify(events)).not.toContain(credentials.accountId);
});
