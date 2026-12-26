import { test } from "node:test";
import assert from "node:assert/strict";
import { NoteProSession } from "../../packages/protocol/dist/index.js";
import { SimulatedNotePro } from "../../packages/protocol/dist/simulator/index.js";
import { journey, Blocked } from "./journey.mjs";
await test("the Mac read journey works over the existing simulator", async () => {
  const device = new SimulatedNotePro();
  const session = await NoteProSession.open(device.connect(), SimulatedNotePro.credentials);
  const observed = [];
  try {
    await journey(session, "smoke", "", (key) => observed.push(key));
    assert.deepEqual(observed, ["state", "battery", "storage", "name", "settings", "recordings"]);
    device.pressRecord();
    await assert.rejects(
      journey(session, "recording", "", () => {}),
      Blocked,
    );
    device.pressRecord();
  } finally {
    await session.close();
  }
});
await test("a discontinuous transfer fails before audio decoding", async () => {
  const { DeviceCommands: C } = await import("../../packages/protocol/dist/index.js");
  let active = 0,
    saved = false;
  const session = {
    async call(cmd) {
      if (cmd === C.getState) return { sessionId: active };
      if (cmd === C.startRecording) active = 123;
      if (cmd === C.stopRecording) {
        active = 0;
        saved = true;
      }
      return { status: 0, sessionId: 123 };
    },
    async listRecordings() {
      return saved ? [{ sessionId: 123, size: 3 }] : [];
    },
    async *readRecording() {
      yield { offset: 1, data: new Uint8Array([1]) };
    },
  };
  await assert.rejects(
    journey(session, "download", "", () => {}),
    /chunk range/,
  );
});
