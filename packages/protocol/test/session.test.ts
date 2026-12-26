import { afterEach, beforeEach, describe, expect, it, vi } from "vite-plus/test";
import {
  AccountRejectedError,
  DeviceCommands,
  DisconnectedError,
  NoteProSession,
  NoReplyError,
  RecordingActiveError,
  TransferAbortedError,
  checkOgg,
  oggDurationSeconds,
  readU16,
  readU32,
} from "../src/index.js";
import { rsaDecryptor } from "../src/library/index.js";
import { SimulatedNotePro } from "../src/simulator/index.js";

const { credentials } = SimulatedNotePro;

/** A plain comparison: `toEqual` takes seconds for a file. */
const sameAs = (expected: Uint8Array | null) => (actual: Uint8Array) =>
  Buffer.compare(actual, expected!) === 0;

async function readAll(
  session: NoteProSession,
  sessionId: number,
  size: number,
  start = 0,
): Promise<Uint8Array> {
  const out = new Uint8Array(size - start);
  for await (const chunk of session.readRecording({ sessionId, size }, start))
    out.set(chunk.data, chunk.offset - start);
  return out;
}

describe("a session with a Note Pro", () => {
  const fetch = vi.fn(() => Promise.reject(new Error("no network")));
  beforeEach(() => vi.stubGlobal("fetch", fetch));
  afterEach(() => {
    expect(fetch).not.toHaveBeenCalled();
    vi.unstubAllGlobals();
  });

  it("opens with stored credentials and no network", async () => {
    const session = await NoteProSession.open(new SimulatedNotePro().connect(), credentials);
    expect(session.handshake).toMatchObject({ status: 0, protocolVersion: 20, version: "V67585" });
    expect(await session.call(DeviceCommands.getBattery, [])).toEqual({
      charging: false,
      level: 82,
    });
    await session.close();
    expect(session.isClosed).toBe(true);
  });

  it("closes while an operation of the connection gets no answer", async () => {
    const connection = new SimulatedNotePro().connect();
    const subscribe = connection.subscribe.bind(connection);
    connection.subscribe = async (...args) => {
      await subscribe(...args);
      return () => new Promise(() => undefined);
    };
    const disconnect = vi.spyOn(connection, "disconnect");
    const session = await NoteProSession.open(connection, credentials);
    await session.close();
    expect(disconnect).toHaveBeenCalledOnce();
  });

  it("is rejected with another account", async () => {
    vi.useFakeTimers();
    try {
      const opening = NoteProSession.open(new SimulatedNotePro().connect(), {
        ...credentials,
        accountId: "someone-else",
      });
      const rejected = expect(opening).rejects.toBeInstanceOf(AccountRejectedError);
      await vi.advanceTimersByTimeAsync(5000);
      await rejected;
    } finally {
      vi.useRealTimers();
    }
  });

  it("times out an unanswered request and accepts a later request", async () => {
    const session = await NoteProSession.open(new SimulatedNotePro().connect(), credentials);
    vi.useFakeTimers();
    try {
      const unanswered = session.call({ ...DeviceCommands.getBattery, request: 0x7ffd }, [], 100);
      const rejected = expect(unanswered).rejects.toBeInstanceOf(NoReplyError);
      await vi.advanceTimersByTimeAsync(100);
      await rejected;
      expect(await session.call(DeviceCommands.getBattery, [])).toEqual({
        charging: false,
        level: 82,
      });
    } finally {
      vi.useRealTimers();
      await session.close();
    }
  });

  it("joins a list that comes in several packets", async () => {
    const device = new SimulatedNotePro({ recordingSeconds: Array.from({ length: 17 }, () => 1) });
    const session = await NoteProSession.open(device.connect(), credentials);
    expect((await session.listRecordings()).map((entry) => entry.sessionId)).toEqual(
      device.sessionIds,
    );
    expect(await session.listRecordings()).toHaveLength(17);
  });

  it("reads two lists at the same time", async () => {
    const device = new SimulatedNotePro({ recordingSeconds: Array.from({ length: 17 }, () => 1) });
    const connection = device.connect();
    const subscribe = connection.subscribe.bind(connection);
    // Over the air, every packet arrives in a turn of its own.
    let last = Promise.resolve();
    connection.subscribe = (service, characteristic, onValue, onError) =>
      subscribe(
        service,
        characteristic,
        (data) => {
          last = last.then(() => new Promise((resolve) => setImmediate(resolve)));
          last = last.then(() => onValue(data));
        },
        onError,
      );
    const session = await NoteProSession.open(connection, credentials);
    const lists = await Promise.all([session.listRecordings(), session.listRecordings()]);
    for (const list of lists)
      expect(list.map((entry) => entry.sessionId)).toEqual(device.sessionIds);
  });

  it("ignores a repeated packet of the list", async () => {
    const device = new SimulatedNotePro({ recordingSeconds: Array.from({ length: 17 }, () => 1) });
    device.repeatListPackets = true;
    const session = await NoteProSession.open(device.connect(), credentials);
    expect((await session.listRecordings()).map((entry) => entry.sessionId)).toEqual(
      device.sessionIds,
    );
  });

  it("lists nothing on an empty device", async () => {
    const session = await NoteProSession.open(
      new SimulatedNotePro({ recordingSeconds: [] }).connect(),
      credentials,
    );
    expect(await session.listRecordings()).toEqual([]);
  });

  it("downloads a file that decrypts to playable audio, also from the middle", async () => {
    const device = new SimulatedNotePro({ recordingSeconds: [12] });
    const session = await NoteProSession.open(device.connect(), credentials);
    const [entry] = await session.listRecordings();
    const file = await readAll(session, entry!.sessionId, entry!.size);
    expect(file).satisfy(sameAs(device.file(entry!.sessionId)));
    const audio = rsaDecryptor(credentials.privateKeyPem)(file);
    checkOgg(audio);
    expect(oggDurationSeconds(audio)).toBe(12);
    expect(await readAll(session, entry!.sessionId, entry!.size, 1000)).satisfy(
      sameAs(file.subarray(1000)),
    );
  });

  it("ignores the end marker of an earlier transfer that arrives after its stop reply", async () => {
    const device = new SimulatedNotePro({ recordingSeconds: [5] });
    const connection = device.connect();
    const session = await NoteProSession.open(connection, credentials);
    const [entry] = await session.listRecordings();
    device.pushEndMarker();
    expect(await readAll(session, entry!.sessionId, entry!.size)).satisfy(
      sameAs(device.file(entry!.sessionId)!),
    );
  });

  it("forgets a request whose write failed", async () => {
    const connection = new SimulatedNotePro().connect();
    const session = await NoteProSession.open(connection, credentials);
    const write = connection.writeCharacteristic.bind(connection);
    connection.writeCharacteristic = () => Promise.reject(new Error("write failed"));
    await expect(session.call(DeviceCommands.getBattery, [])).rejects.toThrow("write failed");
    connection.writeCharacteristic = write;
    expect(await session.call(DeviceCommands.getBattery, [], 500)).toMatchObject({ level: 82 });
  });

  it("starts the next transfer cleanly after a caller stops early", async () => {
    const device = new SimulatedNotePro({ recordingSeconds: [60, 5] });
    const session = await NoteProSession.open(device.connect(), credentials);
    const [long, short] = await session.listRecordings();
    for await (const chunk of session.readRecording(long!)) if (chunk.offset > 1000) break;
    expect(await readAll(session, short!.sessionId, short!.size)).satisfy(
      sameAs(device.file(short!.sessionId)),
    );
  });

  it("runs commands during a transfer, and two transfers one after the other", async () => {
    const device = new SimulatedNotePro({ recordingSeconds: [40, 30] });
    const session = await NoteProSession.open(device.connect(), credentials);
    const entries = await session.listRecordings();
    const [files, battery] = await Promise.all([
      Promise.all(entries.map((entry) => readAll(session, entry.sessionId, entry.size))),
      session.call(DeviceCommands.getBattery, []),
    ]);
    device.sessionIds.forEach((id, index) => expect(files[index]).satisfy(sameAs(device.file(id))));
    expect(battery.level).toBe(82);
  });

  it("records, pauses, resumes and stops, and then lists the recording", async () => {
    let time = 1_800_000_000_000;
    const device = new SimulatedNotePro({ recordingSeconds: [], now: () => time });
    const session = await NoteProSession.open(device.connect(), credentials);
    const started = await session.call(DeviceCommands.startRecording, []);
    expect(started.status).toBe(0);
    await expect(session.listRecordings()).rejects.toBeInstanceOf(RecordingActiveError);
    time += 4000;
    const wrongId = await session.call(DeviceCommands.pauseRecording, [1]);
    expect(wrongId.status).toBe(2);
    expect((await session.call(DeviceCommands.pauseRecording, [started.sessionId])).status).toBe(0);
    time += 60_000;
    expect((await session.call(DeviceCommands.resumeRecording, [started.sessionId])).status).toBe(
      0,
    );
    time += 3000;
    const stopped = await session.call(DeviceCommands.stopRecording, []);
    const [entry] = await session.listRecordings();
    expect(entry).toMatchObject({ sessionId: started.sessionId, size: stopped.fileSize });
    const audio = rsaDecryptor(credentials.privateKeyPem)(
      await readAll(session, entry!.sessionId, entry!.size),
    );
    expect(oggDurationSeconds(audio)).toBe(7);
  });

  it("reports a recording that starts and stops on the device", async () => {
    const device = new SimulatedNotePro();
    const session = await NoteProSession.open(device.connect(), credentials);
    const pushes: number[] = [];
    session.onPush((frame) => pushes.push(readU16(frame, 1), readU32(frame, 3)));
    device.pressRecord();
    device.pressRecord();
    const newest = device.sessionIds.at(-1);
    expect(pushes).toEqual([
      DeviceCommands.startRecording.request,
      newest,
      DeviceCommands.stopRecording.request,
      newest,
    ]);
  });

  it("stops a transfer at once when a recording starts on the device", async () => {
    const device = new SimulatedNotePro({ recordingSeconds: [120] });
    const session = await NoteProSession.open(device.connect(), credentials);
    const [entry] = await session.listRecordings();
    const reading = (async () => {
      for await (const chunk of session.readRecording(entry!))
        if (chunk.offset === 0) device.pressRecord();
    })();
    await expect(reading).rejects.toBeInstanceOf(TransferAbortedError);
  });

  it("fails waiting calls at once when the link drops, and a new session works", async () => {
    const device = new SimulatedNotePro({ recordingSeconds: [120] });
    const session = await NoteProSession.open(device.connect(), credentials);
    const closed = vi.fn();
    session.onClose(closed);
    const [entry] = await session.listRecordings();
    const partial = (async () => {
      for await (const chunk of session.readRecording(entry!))
        if (chunk.offset > 5000) device.dropLink();
    })();
    await expect(partial).rejects.toBeInstanceOf(DisconnectedError);
    expect(closed).toHaveBeenCalledOnce();
    await expect(session.call(DeviceCommands.getBattery, [])).rejects.toBeInstanceOf(
      DisconnectedError,
    );
    const late = vi.fn();
    session.onClose(late);
    expect(late).toHaveBeenCalledOnce();
    const next = await NoteProSession.open(device.connect(), credentials);
    expect(await readAll(next, entry!.sessionId, entry!.size)).satisfy(
      sameAs(device.file(entry!.sessionId)),
    );
  });

  it("deletes a recording", async () => {
    const device = new SimulatedNotePro();
    const session = await NoteProSession.open(device.connect(), credentials);
    const [first] = device.sessionIds;
    await session.deleteRecording(first!);
    expect(device.sessionIds).not.toContain(first);
  });
});
