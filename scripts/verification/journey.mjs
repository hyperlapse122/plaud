import { spawnSync } from "node:child_process";
import { setTimeout as delay } from "node:timers/promises";
import {
  DeviceCommands as C,
  playbackOgg,
  oggDurationSeconds,
  Setting,
  commandOf,
} from "../../packages/protocol/dist/index.js";
import { rsaDecryptor } from "../../packages/protocol/dist/library/index.js";
export class Blocked extends Error {}
export class Difference extends Error {}
function expect(condition, reason) {
  if (!condition) throw new Difference(reason);
}
async function state(session) {
  return (await session.call(C.getState, [])).sessionId;
}
async function capture(session, proof) {
  if (await state(session)) throw new Blocked("recorder busy");
  const before = await session.listRecordings();
  const start = await session.call(C.startRecording, []);
  expect(start.status === 0 && start.sessionId > 0, "start refused");
  const id = start.sessionId;
  try {
    expect(!before.some((r) => r.sessionId === id), "reused identifier");
    expect((await state(session)) === id, "active state");
    proof("start");
    for (const [action, cmd] of Object.entries({
      pause: C.pauseRecording,
      resume: C.resumeRecording,
    })) {
      await delay(1100);
      const reply = await session.call(cmd, [id]);
      expect(reply.status === 0 && reply.sessionId === id, action + " reply");
      proof(action);
    }
    await delay(1500);
  } finally {
    expect((await state(session)) === id, "active recording changed");
    const stop = await session.call(C.stopRecording, [], 10000);
    expect(stop.sessionId === id && (await state(session)) === 0, "stop state");
    proof("stop");
  }
  const item = (await session.listRecordings()).find((r) => r.sessionId === id);
  expect(item?.size > 0, "missing new recording");
  proof("saved");
  return item;
}
async function download(session, item, key, proof) {
  if (item.size > 32000000) throw new Blocked("unexpected test file size");
  const file = new Uint8Array(item.size);
  let offset = 0,
    count = 0;
  for await (const part of session.readRecording(item)) {
    expect(
      part.offset === offset && part.data.length > 0 && offset + part.data.length <= file.length,
      "chunk range",
    );
    file.set(part.data, offset);
    offset += part.data.length;
    count++;
  }
  expect(offset === file.length, "file length");
  proof("download");
  if (count > 1) proof("reassembly");
  const audio = rsaDecryptor(key)(file);
  const playable = playbackOgg(audio);
  if (playable.length < audio.length) proof("secondary-stream-removed");
  expect(oggDurationSeconds(audio) > 0, "empty audio");
  proof("integrity");
  const decoded = spawnSync(
    "ffmpeg",
    [
      "-v",
      "error",
      "-xerror",
      "-f",
      "ogg",
      "-i",
      "pipe:0",
      "-map",
      "0:a:0",
      "-f",
      "s16le",
      "pipe:1",
    ],
    { input: playable, timeout: 15000, maxBuffer: 8000000 },
  );
  if (decoded.error?.code === "ENOENT") throw new Blocked("ffmpeg missing");
  expect(decoded.status === 0 && decoded.stdout.length > 0, "audio decode");
  proof("playback");
}
export async function journey(session, action, key, proof) {
  if (["device-info", "smoke", "full", "reconnect"].includes(action)) {
    await state(session);
    proof("state");
    const battery = await session.call(C.getBattery, []);
    expect(battery.level <= 100, "battery range");
    proof("battery");
    const storage = await session.call(C.getStorage, []);
    expect(storage.totalBytes > 0 && storage.freeBytes <= storage.totalBytes, "storage range");
    proof("storage");
    expect((await session.call(C.getDeviceName, [])).length > 0, "empty name");
    proof("name");
    for (const setting of [Setting.BATTERY_MODE, Setting.BEACON]) {
      const result = await session.call(C.readSetting, [setting]);
      expect(result.setting === setting, "setting mismatch");
    }
    proof("settings");
  }
  if (["recordings", "smoke", "full"].includes(action)) {
    if (await state(session)) throw new Blocked("recorder busy");
    const list = await session.listRecordings();
    expect(new Set(list.map((r) => r.sessionId)).size === list.length, "duplicate entries");
    proof("recordings");
  }
  if (["recording", "download", "full"].includes(action)) {
    const item = await capture(session, proof);
    if (action !== "recording") await download(session, item, key, proof);
  }
  if (action === "button") {
    if (await state(session)) throw new Blocked("recorder busy");
    console.log(
      "Use the physical button to start and then stop a new test recording within 45 seconds.",
    );
    await new Promise((resolve, reject) => {
      let id;
      const timer = setTimeout(() => {
        off();
        reject(new Blocked("button sequence missing"));
      }, 45000);
      const off = session.onPush((frame) => {
        if (commandOf(frame) === 20) {
          const r = C.startRecording.parse(frame);
          if (!r.status) id = r.sessionId;
        }
        if (id && commandOf(frame) === 23 && C.stopRecording.parse(frame).sessionId === id) {
          off();
          clearTimeout(timer);
          resolve();
        }
      });
    });
    expect((await state(session)) === 0, "button state");
    proof("button");
  }
}
