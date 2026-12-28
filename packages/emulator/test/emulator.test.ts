import { once } from "node:events";
import { request } from "node:http";
import { connect as openSocket } from "node:net";
import { afterEach, describe, expect, it, vi } from "vite-plus/test";
import {
  AccountRejectedError,
  DeviceCommands,
  DisconnectedError,
  GattUuids,
  NoteProSession,
  RecordingActiveError,
  TransferAbortedError,
  decryptAudio,
  oggDurationSeconds,
} from "@hyperlapse122/plaud-protocol";
import { WebNotePro } from "@hyperlapse122/plaud-web";
import { createEmulatorRadio, startEmulator } from "../src/index.js";
import { withEmulator } from "../src/testing.js";
import { call, connect, findDevice, openSession, rawClient, until } from "./helpers.js";

const { service, write, notify } = GattUuids;

afterEach(() => vi.restoreAllMocks());

/** A clock that only moves with `advance`. */
function manualClock() {
  let time = 1_800_000_000_000;
  return { now: () => time, advance: (seconds: number) => void (time += seconds * 1000) };
}

describe("an app that uses the emulator as its radio", () => {
  it("records, pauses, resumes, stops, lists, downloads and decrypts", async () => {
    const { now, advance } = manualClock();
    await withEmulator({ recordingSeconds: [], now }, async (running) => {
      const device = await findDevice(running.radio());
      expect(device).toMatchObject({
        serial: "8810000000000001",
        versionCode: 67585,
        bound: true,
      });
      const recorder = await WebNotePro.open(await device.connect(), running.credentials);
      const id = await recorder.start();
      await expect(recorder.listRecordings()).rejects.toBeInstanceOf(RecordingActiveError);
      advance(4);
      await recorder.pause(id);
      advance(60);
      await recorder.resume(id);
      advance(3);
      await recorder.stop(id);

      const [entry] = await recorder.listRecordings();
      expect(entry?.sessionId).toBe(id);
      const parts: Uint8Array[] = [];
      for await (const chunk of recorder.session.readRecording(entry!)) parts.push(chunk.data);
      const file = Buffer.concat(parts);
      expect(file.length).toBe(entry!.size);
      const audio = decryptAudio(file, running.credentials.privateKeyPem);
      expect(oggDurationSeconds(audio)).toBe(7);
      await recorder.close();
    });
  });

  it("listens to the running recording", async () => {
    const { now, advance } = manualClock();
    await withEmulator({ recordingSeconds: [], now }, async (running) => {
      const recorder = await WebNotePro.open(await connect(running), running.credentials);
      const id = await recorder.start();
      advance(2.1);
      const live = recorder.live(id);
      const seconds = async () => oggDurationSeconds((await live.next()).value as Uint8Array);
      expect([await seconds(), await seconds()]).toEqual([1, 1]);
      advance(1);
      expect(await seconds()).toBe(1);
      await call(running, "press_record");
      await expect(live.next()).rejects.toBeInstanceOf(TransferAbortedError);
      const [entry] = await recorder.listRecordings();
      const blob = await recorder.download(entry!);
      expect(oggDurationSeconds(new Uint8Array(await blob.arrayBuffer()))).toBe(3.1);
      await recorder.close();
    });
  });

  it("loses the link, connects again, and the recording has gone on", async () => {
    await withEmulator({}, async (running) => {
      const session = await openSession(running);
      const { sessionId } = await session.call(DeviceCommands.startRecording, []);
      const closed = new Promise<Error>((resolve) => session.onClose(resolve));
      await call(running, "drop_link");
      expect(await closed).toBeInstanceOf(DisconnectedError);
      await expect(session.call(DeviceCommands.getState, [])).rejects.toBeInstanceOf(
        DisconnectedError,
      );

      const next = await openSession(running);
      expect(await next.call(DeviceCommands.getState, [])).toMatchObject({ sessionId });
      await next.close();
    });
  });

  it("hears of the charger and of a refused recording", async () => {
    await withEmulator({ batteryLevel: 50 }, async (running) => {
      const session = await openSession(running);
      const charging = new Promise((resolve) =>
        session.onPush((frame) => resolve(DeviceCommands.getBattery.parse(frame))),
      );
      await call(running, "set_charging", { on: true });
      expect(await charging).toEqual({ charging: true, level: 50 });
      await call(running, "set_fault", { fault: "microphone" });
      expect((await session.call(DeviceCommands.startRecording, [])).status).toBe(3);
      await session.close();
    });
  });

  it("claims a device without an owner, and then other accounts get no answer", async () => {
    await withEmulator({ bound: false, deadlines: { handshakeMs: 100 } }, async (running) => {
      expect((await findDevice(running.radio())).bound).toBe(false);
      await (await openSession(running)).close();
      const device = await findDevice(running.radio());
      expect(device.bound).toBe(true);
      const other = { ...running.credentials, accountId: "another-account" };
      // The device leaves before the session gives up.
      await expect(NoteProSession.open(await device.connect(), other)).rejects.toSatisfy(
        (error) => error instanceof DisconnectedError || error instanceof AccountRejectedError,
      );
    });
  });

  it("finds an emulator that starts after the scan", async () => {
    const first = await startEmulator({ port: 0 });
    const { url, token, port } = first;
    await first.close();
    const problems: string[] = [];
    let running = null;
    const found = new Promise<string>((resolve) => {
      const stop = createEmulatorRadio({ url, token }).scan(
        ({ serial }) => {
          stop();
          resolve(serial);
        },
        (problem) => problems.push(problem),
      );
    });
    try {
      await until(() => problems.length > 0);
      running = await startEmulator({ port, token });
      expect(await found).toBe("8810000000000001");
      expect(problems).toEqual(["bluetoothOff"]);
    } finally {
      await running?.close();
    }
  });

  it("reports an emulator that goes away, also to a connection", async () => {
    const running = await startEmulator({ port: 0 });
    const session = await openSession(running);
    const closed = new Promise<Error>((resolve) => session.onClose(resolve));
    await running.close();
    await running.close();
    expect(await closed).toBeInstanceOf(DisconnectedError);
  });
});

describe("the WebSocket", () => {
  it("lets one phone connect and hides the device from others", async () => {
    await withEmulator({}, async (running) => {
      const second = await findDevice(running.radio());
      const session = await openSession(running);
      await expect(second.connect()).rejects.toMatchObject({ code: "device_unavailable" });

      const scanner = await rawClient(running);
      await scanner.request({ type: "scan_start", requestId: 1 });
      expect(scanner.messages.some(({ type }) => type === "advertisement")).toBe(false);
      await session.close();
      await until(() => scanner.messages.some(({ type }) => type === "advertisement"));
      scanner.close();
      await (await second.connect()).disconnect();
    });
  });

  it("frees the device when the socket of its phone closes", async () => {
    await withEmulator({}, async (running) => {
      const client = await rawClient(running);
      await client.request({ type: "connect", requestId: 1, deviceId: "emulated-note-pro" });
      expect(running.emulator.status().connection).toBe("connected");
      client.close();
      await until(() => running.emulator.status().connection === "none");
      await (await openSession(running)).close();
    });
  });

  it("rejects a write above the MTU", async () => {
    await withEmulator({}, async (running) => {
      const connection = await connect(running);
      const packet = (size: number) => new Uint8Array(size);
      await connection.writeCharacteristic(service, write, packet(20));
      await expect(
        connection.writeCharacteristic(service, write, packet(21)),
      ).rejects.toMatchObject({ code: "mtu_exceeded" });
      expect(await connection.requestMtu!(100)).toBe(100);
      await connection.writeCharacteristic(service, write, packet(97));
      await expect(
        connection.writeCharacteristic(service, write, packet(98)),
      ).rejects.toMatchObject({ code: "mtu_exceeded" });
      await expect(connection.requestMtu!(518)).rejects.toMatchObject({ code: "bad_message" });
      await connection.disconnect();
    });
  });

  it("sends notifications only to a subscriber, and only for known characteristics", async () => {
    await withEmulator({}, async (running) => {
      const connection = await connect(running);
      await connection.requestMtu!(200);
      const signature = Uint8Array.of(0x10, 0xfe, 1, 0, 42);
      await connection.writeCharacteristic(service, write, signature);
      const values: Uint8Array[] = [];
      const stop = await connection.subscribe(service, notify, (value) => values.push(value));
      expect(values).toEqual([]);
      await connection.writeCharacteristic(service, write, signature);
      expect(values).toEqual([Uint8Array.of(0x11, 0xfe, 0)]);
      await stop();
      await connection.writeCharacteristic(service, write, signature);
      expect(values).toHaveLength(1);
      await expect(connection.subscribe(service, write, () => undefined)).rejects.toMatchObject({
        code: "unknown_characteristic",
      });
      await connection.disconnect();
    });
  });

  it("rejects the connection id of an ended connection and of another phone", async () => {
    await withEmulator({}, async (running) => {
      const client = await rawClient(running);
      const connecting = { type: "connect", deviceId: "emulated-note-pro" };
      const { connectionId } = await client.request({ ...connecting, requestId: 1 });
      await client.request({ type: "disconnect", requestId: 2, connectionId });
      const { connectionId: newer } = await client.request({ ...connecting, requestId: 3 });
      expect(newer).not.toBe(connectionId);
      const mtu = { type: "request_mtu", mtu: 100 };
      expect(await client.request({ ...mtu, requestId: 4, connectionId })).toMatchObject({
        type: "error",
        code: "stale_connection",
      });
      const other = await rawClient(running);
      expect(await other.request({ ...mtu, requestId: 1, connectionId: newer })).toMatchObject({
        code: "stale_connection",
      });
      expect(await client.request({ ...mtu, requestId: 5, connectionId: newer })).toMatchObject({
        type: "response",
        mtu: 100,
      });
      client.close();
      other.close();
    });
  });

  it("answers a malformed message and keeps the socket, but closes it for a huge one", async () => {
    await withEmulator({}, async (running) => {
      const client = await rawClient(running);
      client.send("no json");
      await until(() => client.messages.length === 1);
      expect(client.messages[0]).toMatchObject({
        type: "error",
        requestId: null,
        code: "bad_message",
      });
      expect(await client.request({ type: "write", requestId: 7, data: "A" })).toMatchObject({
        code: "bad_message",
      });
      expect(await client.request({ type: "scan_stop", requestId: 8 })).toMatchObject({
        type: "response",
      });
      client.send("x".repeat(64 * 1024 + 1));
      await until(client.isClosed);
    });
  });

  it("drops a phone that names no account in time", async () => {
    await withEmulator({ deadlines: { handshakeMs: 30 } }, async (running) => {
      const connection = await connect(running);
      const lost = new Promise<Error>((resolve) => {
        void connection.subscribe(service, notify, () => undefined, resolve);
      });
      expect((await lost).message).toContain("account");
      await expect(connection.discover()).rejects.toThrow("account");
    });
  });
});

describe("the HTTP API", () => {
  it("asks each endpoint for the token", async () => {
    await withEmulator({}, async (running) => {
      const { httpUrl, token, url } = running;
      const paths = ["/api/status", "/api/events", "/api/stream", "/api/command", "/gatt", "/none"];
      for (const path of paths) {
        expect((await fetch(httpUrl + path)).status).toBe(401);
        expect((await fetch(`${httpUrl}${path}?token=${token}x`)).status).toBe(401);
      }
      const right = { headers: { authorization: `Bearer ${token}` } };
      expect((await fetch(`${httpUrl}/api/status?token=wrong`, right)).status).toBe(401);
      const answer = await fetch(`${httpUrl}/api/status`, right);
      expect(answer.status).toBe(200);
      expect(answer.headers.get("access-control-allow-origin")).toBeNull();
      expect((await fetch(`${httpUrl}/api/status?token=${token}`)).status).toBe(200);

      await expect(rawClient({ ...running, token: "wrong-token" })).rejects.toBeDefined();
      const problem = await new Promise((resolve) => {
        const stop = createEmulatorRadio({ url, token: "wrong-token" }).scan(
          () => undefined,
          (reported) => {
            stop();
            resolve(reported);
          },
        );
      });
      expect(problem).toBe("bluetoothOff");
    });
  });

  it("refuses a request without a usable path and keeps running", async () => {
    await withEmulator({}, async (running) => {
      for (const headers of [{}, { connection: "Upgrade", upgrade: "websocket" }]) {
        const status = await new Promise((resolve, reject) => {
          request({ host: "127.0.0.1", port: running.port, path: "//", headers }, (response) => {
            response.resume();
            resolve(response.statusCode);
          })
            .on("error", reject)
            .end();
        });
        expect(status).toBe(401);
      }
      await (await openSession(running)).close();
    });
  });

  it("closes while a refused client keeps its socket open", async () => {
    const running = await startEmulator({ port: 0 });
    const socket = openSocket({ host: "127.0.0.1", port: running.port, allowHalfOpen: true });
    socket.on("error", () => undefined);
    socket.write(
      "GET /gatt HTTP/1.1\r\nHost: x\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\r\n",
    );
    try {
      expect(String((await once(socket, "data"))[0])).toContain("401");
      await running.close();
    } finally {
      socket.destroy();
    }
  });

  it("runs commands and shows their effect", async () => {
    await withEmulator({ recordingSeconds: [5] }, async (running) => {
      const status = async (method: string, params?: unknown) => {
        const response = await call(running, method, params);
        expect(response.status).toBe(200);
        return ((await response.json()) as { status: unknown }).status;
      };
      expect(await status("press_record")).toMatchObject({ recording: { state: "recording" } });
      expect(await status("pause")).toMatchObject({ recording: { state: "paused" } });
      expect(await status("resume")).toMatchObject({ recording: { state: "recording" } });
      expect(await status("press_record")).toMatchObject({ recording: null });
      expect(await status("set_battery", { level: 7 })).toMatchObject({ battery: { level: 7 } });
      expect(await status("set_usb_disk", { on: true })).toMatchObject({ usbDisk: true });
      expect(await status("set_fault", { fault: "storage_full" })).toMatchObject({
        fault: "storage_full",
      });
      const added = await call(running, "add_recording", { seconds: 3, startedAt: 1_700_000_000 });
      expect(await added.json()).toMatchObject({ result: { sessionId: 1_700_000_000 } });
      expect(running.emulator.status().recordings).toHaveLength(3);
      expect(await status("reset")).toMatchObject({
        battery: { level: 82 },
        usbDisk: false,
        fault: null,
      });
      expect(running.emulator.status().recordings).toHaveLength(1);
    });
  });

  it.each([
    ["no such method", { method: "toString" }],
    ["a missing parameter", { method: "set_battery" }],
    ["a parameter out of range", { method: "set_battery", params: { level: 101 } }],
    ["an unknown parameter", { method: "pause", params: { now: true } }],
    ["a pause without a recording", { method: "pause" }],
    ["no method", {}],
  ])("answers 400 for %s", async (_name, body) => {
    await withEmulator({}, async ({ httpUrl, token }) => {
      const response = await fetch(`${httpUrl}/api/command?token=${token}`, {
        method: "POST",
        body: JSON.stringify(body),
      });
      expect(response.status).toBe(400);
      expect(await response.json()).toEqual({ error: expect.any(String) });
    });
  });

  it("limits the size of a body", async () => {
    await withEmulator({}, async ({ httpUrl, token }) => {
      const response = await fetch(`${httpUrl}/api/command?token=${token}`, {
        method: "POST",
        body: "x".repeat(64 * 1024 + 1),
      });
      expect(response.status).toBe(413);
    });
  });

  it("lists and streams events, without secrets", async () => {
    await withEmulator({}, async (running) => {
      const { httpUrl, token, credentials } = running;
      const session = await openSession(running);
      await call(running, "set_battery", { level: 20 });
      await session.close();
      const text = await (await fetch(`${httpUrl}/api/events?token=${token}`)).text();
      const { events } = JSON.parse(text) as { events: { seq: number; kind: string }[] };
      expect(events).toContainEqual(expect.objectContaining({ kind: "command", id: 1 }));
      expect(events).toContainEqual(
        expect.objectContaining({ kind: "battery", level: 20, charging: false }),
      );
      for (const secret of [token, credentials.accountId, credentials.serialSignature])
        expect(text).not.toContain(secret);

      const since = events.at(-2)!.seq;
      const rest = await fetch(`${httpUrl}/api/events?since=${since}&token=${token}`);
      expect(await rest.json()).toEqual({ events: events.slice(-1) });
      expect((await fetch(`${httpUrl}/api/events?since=x&token=${token}`)).status).toBe(400);

      const stream = await fetch(`${httpUrl}/api/stream?since=${since}&token=${token}`);
      const reader = stream.body!.pipeThrough(new TextDecoderStream()).getReader();
      let received = "";
      const readUntil = async (part: string) => {
        while (!received.includes(part)) received += (await reader.read()).value ?? "";
      };
      await readUntil(`id: ${since + 1}\n`);
      await call(running, "set_battery", { level: 21 });
      await readUntil('"level":21');
      await reader.cancel();
    });
  });
});

it("fails for a taken port that was asked for", async () => {
  await withEmulator({}, async ({ port }) => {
    await expect(startEmulator({ port })).rejects.toMatchObject({ code: "EADDRINUSE" });
  });
});

it("tells the addresses for the local network only with lan", async () => {
  await withEmulator({}, ({ lanUrls }) => expect(lanUrls).toEqual([]));
  await withEmulator({ lan: true }, async (running) => {
    expect((await fetch(`${running.httpUrl}/api/status`)).status).toBe(401);
    for (const url of running.lanUrls) expect(url).toMatch(/^ws:\/\/[\d.]+:\d+\/gatt$/);
  });
});
