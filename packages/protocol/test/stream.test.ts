import { expect, test } from "vite-plus/test";
import {
  liveOgg,
  oggDurationSeconds,
  checkOgg,
  encodeOggOpus,
  concatBytes,
  NoteProSession,
  TransferAbortedError,
} from "../src/index.js";
import { SimulatedNotePro } from "../src/simulator/index.js";

async function* split(file: Uint8Array, size: number) {
  for (let offset = 0; offset < file.length; offset += size)
    yield { offset, data: file.subarray(offset, offset + size) };
}
test("encrypted chunks yield each second exactly once across unaligned boundaries", async () => {
  const device = new SimulatedNotePro({ recordingSeconds: [5] });
  const session = await NoteProSession.open(device.connect(), SimulatedNotePro.credentials);
  try {
    const file = device.file(device.sessionIds[0]!)!;
    for (const size of [37, 208, 4096]) {
      const durations = [];
      for await (const batch of liveOgg(
        split(file, size),
        SimulatedNotePro.credentials.privateKeyPem,
      )) {
        checkOgg(batch);
        durations.push(oggDurationSeconds(batch));
      }
      expect(durations).toEqual([1, 1, 1, 1, 1]);
    }
  } finally {
    await session.close();
  }
});
test("rejects corrupt pages and gaps before playback", async () => {
  const file = encodeOggOpus([Uint8Array.of(1, 2, 3)]);
  file[file.length - 1] = 4;
  await expect(liveOgg(split(file, 11), "").next()).rejects.toThrow("checksum");
  async function* gap() {
    yield { offset: 5, data: file };
  }
  await expect(liveOgg(gap(), "").next()).rejects.toThrow("Noncontiguous");
});
test("does not replay a page when the next page is incomplete", async () => {
  const file = encodeOggOpus(Array.from({ length: 51 }, () => Uint8Array.of(1, 2)));
  const batches = [];
  for await (const batch of liveOgg(split(file.subarray(0, -1), 17), "")) batches.push(batch);
  expect(oggDurationSeconds(concatBytes(...batches))).toBe(1);
});
test("aborting an ongoing transfer frees the session for another download", async () => {
  const device = new SimulatedNotePro();
  const session = await NoteProSession.open(device.connect(), SimulatedNotePro.credentials);
  try {
    const file = (await session.listRecordings())[0]!;
    const controller = new AbortController();
    const stream = session.readRecording(file, 0, controller.signal);
    await stream.next();
    controller.abort();
    await expect(stream.next()).rejects.toBeInstanceOf(TransferAbortedError);
    let size = 0;
    for await (const part of session.readRecording(file)) size += part.data.length;
    expect(size).toBe(file.size);
  } finally {
    await session.close();
  }
});

test("segment resets use the file counter across arbitrary packet boundaries", async () => {
  const device = new SimulatedNotePro({ recordingSeconds: [3] });
  const session = await NoteProSession.open(device.connect(), SimulatedNotePro.credentials);
  try {
    const original = device.file(device.sessionIds[0]!)!;
    const { privateKeyPem } = SimulatedNotePro.credentials;
    const { decryptAudio, u32, crc16 } = await import("../src/index.js");
    const file = original.slice();
    file.set(decryptAudio(original, privateKeyPem), 512);
    file.set(u32(7), 0x80);
    file.set(u32(777), 0x90);
    file.set(u32(crc16(file.subarray(16, 512))), 12);
    file.set(decryptAudio(file, privateKeyPem), 512);
    const durations = [];
    for await (const batch of liveOgg(split(file, 208), privateKeyPem))
      durations.push(oggDurationSeconds(batch));
    expect(durations).toEqual([1, 1, 1]);
  } finally {
    await session.close();
  }
});
