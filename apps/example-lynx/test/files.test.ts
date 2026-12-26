import { afterEach, beforeEach, expect, test, vi } from "vite-plus/test";
import { hostFiles } from "../src/host/files";
import { callHost } from "../src/host/host";
import { FakeHost } from "./fakeHost";

const KIB = 1024;

let host: FakeHost;

beforeEach(() => {
  host = new FakeHost();
  vi.stubGlobal("NativeModules", { PlaudExample: host });
});

afterEach(() => vi.unstubAllGlobals());

const numbered = (length: number): Uint8Array => Uint8Array.from({ length }, (_, i) => i % 251);

test("many small packets reach the file in order and in few calls", async () => {
  const content = numbered(150 * KIB);
  const file = await hostFiles("library").openAppend("a.opus");
  for (let start = 0; start < content.length; start += 480)
    await file.append(content.subarray(start, start + 480));
  expect(file.size).toBe(content.length);
  await file.close();
  expect(host.files.get("library/a.opus")).toEqual(content);
  expect(host.appends.length).toBeLessThan(6);
});

test("a packet that is larger than the buffer keeps its place", async () => {
  const content = numbered(200 * KIB);
  const file = await hostFiles("library").openAppend("a.opus");
  await file.append(content.subarray(0, 10));
  await file.append(content.subarray(10, 150 * KIB));
  await file.append(content.subarray(150 * KIB));
  await file.close();
  expect(host.files.get("library/a.opus")).toEqual(content);
});

test("an opened file exists before its first packet and continues at its end", async () => {
  const files = hostFiles("library");
  await files.openAppend("a.opus");
  expect(await files.size("a.opus")).toBe(0);
  await files.write("a.opus", numbered(3));
  const file = await files.openAppend("a.opus");
  expect(file.size).toBe(3);
  await file.append(new Uint8Array([9]));
  await file.close();
  expect(await files.read("a.opus")).toEqual(new Uint8Array([0, 1, 2, 9]));
});

test("a view into a larger buffer writes only its own bytes", async () => {
  const files = hostFiles("library");
  await files.write("a.json", numbered(10).subarray(2, 5));
  expect(await files.read("a.json")).toEqual(new Uint8Array([2, 3, 4]));
});

test("a missing file has no content, and a failed write reports the reason", async () => {
  const files = hostFiles("library");
  expect(await files.read("missing")).toBeNull();
  host.writeError = "No space left";
  await expect(files.write("a.json", numbered(1))).rejects.toThrow("No space left");
});

test("an error of the host rejects the call", async () => {
  await expect(callHost("fly")).rejects.toThrow("Unknown method fly");
});
