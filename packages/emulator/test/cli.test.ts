import { type ChildProcess, spawn, spawnSync } from "node:child_process";
import { once } from "node:events";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { NoteProSession } from "@hyperlapse122/plaud-protocol";
import { SimulatedNotePro } from "@hyperlapse122/plaud-protocol/simulator";
import { afterEach, expect, it } from "vite-plus/test";
import { createEmulatorRadio } from "../src/client.js";
import { findDevice, until } from "./helpers.js";

const cli = fileURLToPath(new URL("../dist/cli.js", import.meta.url));
let child: ChildProcess | null = null;
afterEach(() => child?.kill("SIGKILL"));

async function serve(...args: string[]) {
  const started = spawn(process.execPath, [cli, "serve", ...args], {
    stdio: ["ignore", "pipe", "inherit"],
  });
  child = started;
  const lines: string[] = [];
  const reader = createInterface({ input: started.stdout });
  reader.on("line", (line) => lines.push(line));
  await once(reader, "line");
  const start = JSON.parse(lines[0]!) as {
    url: string;
    httpUrl: string;
    token: string;
    port: number;
    lanUrls?: string[];
  };
  return { started, start, lines };
}

const run = (...args: string[]) =>
  spawnSync(process.execPath, [cli, ...args], { encoding: "utf8" });

it("serves a device, takes commands, and ends at SIGTERM with an open session", async () => {
  const { started, start, lines } = await serve(
    "--port=0",
    "--token=test-token",
    "--battery=40",
    "--recordings=3,4",
    "--unbound",
  );
  expect(start).toEqual({
    url: `ws://127.0.0.1:${start.port}/gatt`,
    httpUrl: `http://127.0.0.1:${start.port}`,
    token: "test-token",
    port: start.port,
  });
  const device = await findDevice(createEmulatorRadio(start));
  expect(device.bound).toBe(false);
  const session = await NoteProSession.open(await device.connect(), SimulatedNotePro.credentials);
  expect(await session.listRecordings()).toHaveLength(2);

  const access = ["--url", start.url, "--token", start.token];
  const sent = run("send", "set_battery", '{"level":12}', ...access);
  expect(JSON.parse(sent.stdout)).toMatchObject({ status: { battery: { level: 12 } } });
  expect(JSON.parse(run("status", ...access).stdout)).toMatchObject({
    connection: "open",
    bound: true,
    battery: { level: 12 },
  });
  const refused = run("status", "--url", start.httpUrl, "--token", "wrong-token");
  expect(refused.status).toBe(1);
  expect(refused.stderr).toContain("401");

  const exit = once(started, "exit");
  started.kill("SIGTERM");
  expect(await exit).toEqual([0, null]);
  await until(() => session.isClosed);
  expect(lines).toHaveLength(1);
});

it("ends at SIGINT and lists the addresses for the local network", async () => {
  const { started, start } = await serve("--port", "0", "--lan");
  expect(start.token.length).toBeGreaterThanOrEqual(32);
  expect(start.lanUrls).toBeInstanceOf(Array);
  const exit = once(started, "exit");
  started.kill("SIGINT");
  expect(await exit).toEqual([0, null]);
});

it.each([
  [],
  ["fly"],
  ["serve", "--port", "x"],
  ["serve", "--port", "65536"],
  ["serve", "--battery", "101"],
  ["serve", "--recordings", "1,x"],
  ["serve", "--token", "short"],
  ["serve", "--what"],
  ["send", "fly", "--url", "http://127.0.0.1:1", "--token", "t"],
  ["send", "pause", "{", "--url", "http://127.0.0.1:1", "--token", "t"],
  ["status"],
])("exits with 2 for %j", (...args) => {
  const { status, stdout, stderr } = run(...args);
  expect(status).toBe(2);
  expect(stdout).toBe("");
  expect(stderr).toContain("Usage:");
});
