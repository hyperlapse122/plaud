import { createCipheriv, generateKeyPairSync, publicEncrypt, constants } from "node:crypto";
import { mkdir, mkdtemp, readFile, readdir, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vite-plus/test";
import {
  RecordingLibrary,
  audioName,
  cleanTitle,
  deleteFromSource,
  planCleanup,
  rsaDecryptor,
  syncRecordings,
  type RecordingSource,
} from "../src/library/index.js";
import { crc16, playbackOgg } from "../src/index.js";
import { nodeFiles } from "./nodeFiles.js";

process.env.TZ = "Asia/Seoul";
const rsa = generateKeyPairSync("rsa", { modulusLength: 2048 });
const decrypt = rsaDecryptor(rsa.privateKey.export({ type: "pkcs8", format: "pem" }).toString());
const FIRST = 1798264800;
const SECOND = FIRST + 86400;

/** Ogg pages that each hold one text. */
function ogg(...texts: string[]): Buffer {
  return streamPages(0, texts);
}

function streamPages(serial: number, texts: string[]): Buffer {
  return Buffer.concat(
    texts.map((content, index) => {
      const page = Buffer.alloc(28 + content.length);
      page.write("OggS");
      page.writeUInt32LE(serial, 14);
      page.writeUInt32LE(index, 18);
      page.writeUInt8(1, 26);
      page.writeUInt8(content.length, 27);
      page.write(content, 28);
      let crc = 0;
      for (const byte of page) {
        crc ^= byte << 24;
        for (let bit = 0; bit < 8; bit++)
          crc = crc & 0x80000000 ? (crc << 1) ^ 0x04c11db7 : crc << 1;
      }
      page.writeUInt32LE(crc >>> 0, 22);
      return page;
    }),
  );
}

function encryptedRecording(...texts: string[]): Buffer {
  const key = Buffer.alloc(32, 7);
  const header = Buffer.alloc(512);
  header.write("PLAUD.AI");
  header.writeUInt16LE(1, 0x08);
  header.writeUInt16LE(512, 0x0a);
  publicEncrypt({ key: rsa.publicKey, padding: constants.RSA_PKCS1_PADDING }, key).copy(
    header,
    0x100,
  );
  header.writeUInt32LE(crc16(header.subarray(16)), 0x0c);
  const cipher = createCipheriv("chacha20", key, Buffer.alloc(16));
  return Buffer.concat([header, cipher.update(ogg(...texts))]);
}

class FakeDevice implements RecordingSource {
  readonly files = new Map<number, Buffer>();
  readonly reads: [number, number][] = [];
  /** Each read ends after this many bytes. */
  readLimit = Infinity;
  ignoreDelete = false;

  async list() {
    return [...this.files].map(([sessionId, data]) => ({ sessionId, size: data.length }));
  }
  async *read(recording: { sessionId: number }, startOffset: number) {
    this.reads.push([recording.sessionId, startOffset]);
    const data = this.files.get(recording.sessionId) ?? Buffer.alloc(0);
    const end = Math.min(data.length, startOffset + this.readLimit);
    for (let offset = startOffset; offset < end; offset += 200) {
      yield { offset, data: data.subarray(offset, Math.min(end, offset + 200)) };
    }
  }
  async delete(sessionId: number) {
    if (!this.ignoreDelete) this.files.delete(sessionId);
  }
}

let root: string;
let device: FakeDevice;
let library: RecordingLibrary;
const originalPath = (sessionId: number) => join(root, library.originalPath(sessionId));
const text = async (...path: string[]) => readFile(join(root, ...path));
const day = "audio/2026-12/2026-12-26";
const firstAudio = `${day}/${audioName(FIRST, null)}`;

beforeEach(async () => {
  root = await mkdtemp(join(tmpdir(), "plaud-library-"));
  device = new FakeDevice();
  device.files.set(FIRST, encryptedRecording("first"));
  device.files.set(SECOND, encryptedRecording("second"));
  library = await RecordingLibrary.open(nodeFiles(root), decrypt);
});
afterEach(() => rm(root, { recursive: true }));

describe("sync", () => {
  it("stores the original and a playable file, then skips both", async () => {
    const added = await syncRecordings(device, library);
    expect(added.map((item) => item.result)).toEqual(["added", "added"]);
    expect(await readFile(originalPath(FIRST))).toEqual(device.files.get(FIRST));
    expect(await text(firstAudio)).toEqual(ogg("first"));
    const reopened = await RecordingLibrary.open(nodeFiles(root), decrypt);
    expect((await syncRecordings(device, reopened)).map((item) => item.result)).toEqual([
      "unchanged",
      "unchanged",
    ]);
    expect(device.reads).toHaveLength(2);
  });

  it("continues an interrupted download, also in a later run", async () => {
    device.readLimit = 100;
    expect(await syncRecordings(device, library, { sessionIds: [FIRST] })).toMatchObject([
      { result: "failed" },
    ]);
    expect(library.recordings()).toEqual([]);
    device.readLimit = Infinity;
    const [result] = await syncRecordings(device, library, { sessionIds: [FIRST] });
    expect(result).toMatchObject({ result: "added", resumedFrom: 300 });
    expect(await text(firstAudio)).toEqual(ogg("first"));
  });

  it("downloads a recording again after it grew", async () => {
    await syncRecordings(device, library);
    device.files.set(FIRST, encryptedRecording("first", "more"));
    await syncRecordings(device, library);
    expect(await text(firstAudio)).toEqual(ogg("first", "more"));
  });

  it("keeps the old audio when there is no room for the audio of a grown recording", async () => {
    const files = nodeFiles(root);
    const write = files.write.bind(files);
    let isFull = false;
    files.write = async (path, data) => {
      if (isFull && path.endsWith(".ogg")) throw new Error("no space");
      await write(path, data);
    };
    library = await RecordingLibrary.open(files, decrypt);
    await syncRecordings(device, library, { sessionIds: [FIRST] });
    isFull = true;
    device.files.set(FIRST, encryptedRecording("first", "more"));
    await syncRecordings(device, library, { sessionIds: [FIRST] });
    expect(await text(firstAudio)).toEqual(ogg("first"));
    isFull = false;
    await syncRecordings(device, library, { sessionIds: [FIRST] });
    expect(await text(firstAudio)).toEqual(ogg("first", "more"));
  });

  it("writes the index in the order of the changes", async () => {
    const files = nodeFiles(root);
    const write = files.write.bind(files);
    let delay = 20;
    files.write = async (path, data) => {
      if (path === "library.json")
        await new Promise((resolve) => setTimeout(resolve, (delay -= 10)));
      await write(path, data);
    };
    library = await RecordingLibrary.open(files, decrypt);
    await syncRecordings(device, library);
    delay = 40;
    await Promise.all(["one", "two", "three"].map((title) => library.rename(FIRST, title)));
    expect((await RecordingLibrary.open(files, decrypt)).get(FIRST)?.title).toBe("three");
  });

  it("keeps the library copy when the device file shrinks or changes", async () => {
    device.files.set(FIRST, encryptedRecording("first", "more"));
    await syncRecordings(device, library);
    for (const changed of [encryptedRecording("x"), encryptedRecording("other", "long", "text")]) {
      device.files.set(FIRST, changed);
      expect((await syncRecordings(device, library))[0]).toMatchObject({ result: "failed" });
      expect(await text(firstAudio)).toEqual(ogg("first", "more"));
    }
  });

  it("downloads a damaged original again", async () => {
    await syncRecordings(device, library);
    await writeFile(originalPath(FIRST), Buffer.alloc(device.files.get(FIRST)?.length ?? 0));
    expect((await syncRecordings(device, library))[0]).toMatchObject({ result: "added" });
    expect(await readFile(originalPath(FIRST))).toEqual(device.files.get(FIRST));
  });

  it("keeps good audio when the original is missing and the device file is damaged", async () => {
    await syncRecordings(device, library);
    await rm(originalPath(FIRST));
    const good = device.files.get(FIRST) ?? Buffer.alloc(0);
    for (const broken of [
      good.subarray(0, -10),
      Buffer.concat([good.subarray(0, -10), Buffer.alloc(10)]),
    ]) {
      device.files.set(FIRST, broken);
      expect((await syncRecordings(device, library))[0]).toMatchObject({ result: "failed" });
      expect(await text(firstAudio)).toEqual(ogg("first"));
    }
  });

  it("keeps an original that the index does not know when the device file is damaged", async () => {
    await syncRecordings(device, library);
    await rm(join(root, "library.json"));
    const good = device.files.get(FIRST) ?? Buffer.alloc(0);
    device.files.set(FIRST, Buffer.concat([good.subarray(0, -1), Buffer.from([1])]));
    const reopened = await RecordingLibrary.open(nodeFiles(root), decrypt);
    expect((await syncRecordings(device, reopened))[0]).toMatchObject({ result: "failed" });
    expect(await readFile(originalPath(FIRST))).toEqual(good);
  });

  it("downloads a recording again when the first download was damaged", async () => {
    const good = device.files.get(FIRST) ?? Buffer.alloc(0);
    const bad = Buffer.from(good);
    bad.writeUInt8(bad.readUInt8(bad.length - 1) ^ 1, bad.length - 1);
    device.files.set(FIRST, bad);
    const damaged = { audioError: expect.stringContaining("wrong checksum") };
    expect((await syncRecordings(device, library))[0]).toMatchObject({
      result: "added",
      ...damaged,
    });
    expect((await syncRecordings(device, library))[0]).toMatchObject({
      result: "unchanged",
      ...damaged,
    });
    device.files.set(FIRST, good);
    expect((await syncRecordings(device, library))[0]).toMatchObject({
      result: "added",
      audioError: null,
    });
    expect(await text(firstAudio)).toEqual(ogg("first"));
  });

  it("does not accept a damaged partial file as a verified copy", async () => {
    const size = device.files.get(FIRST)?.length ?? 0;
    const partial = Buffer.from(device.files.get(FIRST) ?? []).fill(0, 530);
    await mkdir(join(root, "originals"));
    await writeFile(`${originalPath(FIRST)}.${size}.part`, partial.subarray(0, size - 2));
    expect((await syncRecordings(device, library))[0]).toMatchObject({
      audioError: expect.stringContaining("damaged"),
    });
    await expect(deleteFromSource(device, library, [FIRST])).rejects.toThrow(/no verified copy/);
  });

  it("rejects a damaged header and continues with the next recording", async () => {
    device.files.get(FIRST)?.writeUInt8(9, 0x30);
    const results = await syncRecordings(device, library);
    expect(results).toMatchObject([
      { result: "failed", error: "the file header is damaged" },
      { result: "added" },
    ]);
  });

  it("keeps the original when the key does not fit", async () => {
    const other = generateKeyPairSync("rsa", { modulusLength: 2048 }).privateKey.export({
      type: "pkcs8",
      format: "pem",
    });
    library = await RecordingLibrary.open(nodeFiles(root), rsaDecryptor(other.toString()));
    const [result] = await syncRecordings(device, library, { sessionIds: [FIRST] });
    expect(result).toMatchObject({ result: "added", audioError: expect.any(String) });
    await expect(deleteFromSource(device, library, [FIRST])).rejects.toThrow(/no verified copy/);
    expect(await library.rename(FIRST, "Meeting")).toMatchObject({ result: "unplayable" });
    library = await RecordingLibrary.open(nodeFiles(root), decrypt);
    expect(library.get(FIRST)).toMatchObject({ title: "Meeting", audio: null });
    expect(await syncRecordings(device, library, { sessionIds: [FIRST] })).toMatchObject([
      { result: "unchanged", audioError: null },
    ]);
    await deleteFromSource(device, library, [FIRST]);
  });

  it("continues past a recording that cannot be decrypted", async () => {
    device.files.set(FIRST, Buffer.from("not a recording"));
    await syncRecordings(device, library);
    expect((await library.organize("month")).files.map((file) => file.result)).toEqual([
      "unplayable",
      "done",
    ]);
    await library.trash(FIRST);
    expect(await library.restore(FIRST)).toMatchObject({ result: "unplayable" });
    expect(library.get(FIRST)?.state).toBe("stored");
  });
});

describe("organize", () => {
  beforeEach(() => syncRecordings(device, library));

  it("changes the layout, removes empty folders and reports foreign files", async () => {
    await writeFile(join(root, "audio", "note.txt"), "mine");
    const result = await library.organize("month");
    expect(result.files.map((file) => file.result)).toEqual(["done", "done"]);
    expect(result.untracked).toEqual([join("audio", "note.txt")]);
    expect((await readdir(join(root, "audio", "2026-12"))).sort()).toEqual([
      audioName(FIRST, null),
      audioName(SECOND, null),
    ]);
  });

  it("renames safely and rebuilds a missing file", async () => {
    const renamed = await library.rename(FIRST, "../주간/회의: 1");
    expect(renamed.path).toBe(join(day, audioName(FIRST, "주간 회의 1")));
    await rm(join(root, renamed.path));
    expect((await library.organize()).files[0]).toMatchObject({ result: "done" });
    expect(await text(renamed.path)).toEqual(ogg("first"));
  });

  it("does not overwrite a foreign file at the target", async () => {
    const target = join(root, day, audioName(FIRST, "x"));
    await writeFile(target, "mine");
    expect(await library.rename(FIRST, "x")).toMatchObject({ result: "conflict" });
    expect(await readFile(target, "utf8")).toBe("mine");
    expect(await text(firstAudio)).toEqual(ogg("first"));
  });

  it("changes only the case of a title", async () => {
    await library.rename(FIRST, "meeting");
    expect(await library.rename(FIRST, "Meeting")).toMatchObject({ result: "done" });
    expect(await readdir(join(root, day))).toEqual([audioName(FIRST, "Meeting")]);
  });

  it("cleans titles", () => {
    expect(cleanTitle(" ..// ")).toBeNull();
    expect(cleanTitle("a\u0000b\\c")).toBe("a b c");
    expect(Array.from(cleanTitle("가".repeat(99)) ?? "")).toHaveLength(60);
  });

  it("cleans titles in an engine without `normalize`", () => {
    const normalize = Object.getOwnPropertyDescriptor(String.prototype, "normalize")!;
    Reflect.deleteProperty(String.prototype, "normalize");
    try {
      expect(cleanTitle(" 주간/회의 ")).toBe("주간 회의");
    } finally {
      Object.defineProperty(String.prototype, "normalize", normalize);
    }
  });
});

describe("delete", () => {
  beforeEach(() => syncRecordings(device, library));

  it("trashes, restores and purges local files without touching the device", async () => {
    await library.trash(FIRST);
    await expect(text(firstAudio)).rejects.toThrow();
    expect((await syncRecordings(device, library))[0]).toMatchObject({ result: "deleted here" });
    await library.restore(FIRST);
    expect(await text(firstAudio)).toEqual(ogg("first"));
    await library.trash(FIRST);
    expect(await library.emptyTrash()).toEqual([FIRST]);
    expect(await readdir(join(root, "trash"))).toEqual([]);
    expect((await syncRecordings(device, library))[0]).toMatchObject({ result: "deleted here" });
    expect(device.files.size).toBe(2);
  });

  it("restores the trashed audio even without the original, and stays trashed on a conflict", async () => {
    await library.trash(FIRST);
    await rm(join(root, "trash", `${FIRST}.bin`));
    await mkdir(join(root, day), { recursive: true });
    await writeFile(join(root, firstAudio), "mine");
    expect(await library.restore(FIRST)).toMatchObject({ result: "conflict" });
    expect(library.get(FIRST)?.state).toBe("trashed");
    await rm(join(root, firstAudio));
    expect(await library.restore(FIRST)).toMatchObject({ result: "done" });
    expect(await text(firstAudio)).toEqual(ogg("first"));
  });

  it("refuses to delete from the device when the audio file is damaged", async () => {
    await writeFile(join(root, firstAudio), "");
    await expect(deleteFromSource(device, library, [FIRST])).rejects.toThrow(/no verified copy/);
  });

  it("names what it deleted before a failure", async () => {
    const remove = device.delete.bind(device);
    device.delete = async (id) =>
      id === SECOND ? Promise.reject(new Error("timeout")) : remove(id);
    await expect(deleteFromSource(device, library, [FIRST, SECOND])).rejects.toThrow(
      `Deleted before it: ${FIRST}`,
    );
  });

  it("deletes from the device only with an intact local copy", async () => {
    await writeFile(originalPath(SECOND), "broken");
    await expect(deleteFromSource(device, library, [FIRST, SECOND])).rejects.toThrow(
      /nothing was deleted/,
    );
    expect(device.files.size).toBe(2);
    expect(await deleteFromSource(device, library, [FIRST])).toEqual([FIRST]);
    expect([...device.files.keys()]).toEqual([SECOND]);
    expect(await deleteFromSource(device, library, [SECOND], { withoutCopy: true })).toEqual([
      SECOND,
    ]);
  });

  it("fails when the device keeps the recording", async () => {
    device.ignoreDelete = true;
    await expect(deleteFromSource(device, library, [FIRST])).rejects.toThrow(/still lists/);
  });

  it("plans cleanup by age, count and local copy", async () => {
    const now = new Date((SECOND + 3600) * 1000);
    const chosen = async (rule: object) =>
      (await planCleanup(device, library, { now, ...rule })).delete.map((item) => item.sessionId);
    expect(await chosen({})).toEqual([SECOND, FIRST]);
    expect(await chosen({ keepDays: 1 })).toEqual([FIRST]);
    expect(await chosen({ keepNewest: 2 })).toEqual([]);
    await library.trash(FIRST);
    expect(await chosen({ keepDays: 1 })).toEqual([]);
    expect(device.files.size).toBe(2);
  });
});

it("keeps only the audio stream in the playback copy, checking all pages first", () => {
  const audio = ogg("OpusHead", "OpusTags", "data");
  const extra = streamPages(2, ["metadata"]);
  const firstPageSize = 28 + "OpusHead".length;
  const combined = Buffer.concat([
    audio.subarray(0, firstPageSize),
    extra,
    audio.subarray(firstPageSize),
  ]);
  expect(Buffer.from(playbackOgg(combined))).toEqual(audio);
  combined[firstPageSize + 28] = 0;
  expect(() => playbackOgg(combined)).toThrow(/checksum/);
});
