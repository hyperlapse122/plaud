#!/usr/bin/env node
import { parseArgs } from "node:util";
import {
  CommandError,
  batteryLevel,
  emulatorCommands,
  isEmulatorCommand,
  recordingSeconds,
} from "./commands.js";
import { DEFAULT_PORT, startEmulator } from "./server.js";

const USAGE = `Usage:
  plaud-emulator serve [options]                  Run an emulated Note Pro
  plaud-emulator send <method> [params] --url <url> --token <token>
                                                  Control a running emulator
  plaud-emulator status --url <url> --token <token>

Options of serve:
  --port <number>         Port, or 0 for a free one (default ${DEFAULT_PORT})
  --lan                   Also accept devices of the local network
  --token <text>          Token of 8 characters at least (default: random)
  --battery <percent>     Battery level
  --unbound               A device without an account
  --recordings <list>     Seconds of each recording, for example 12,95,34

Methods of send, with params as JSON:
${Object.entries(emulatorCommands)
  .map(([name, { description }]) => `  ${name.padEnd(24)}${description}`)
  .join("\n")}
`;

class UsageError extends Error {}

const integerOption = (name: string, text: string): number => {
  if (!/^\d+$/.test(text)) throw new UsageError(`${name} must be an integer`);
  return Number(text);
};

async function serve(args: string[]): Promise<void> {
  const { values } = parseArgs({
    args,
    options: {
      port: { type: "string" },
      lan: { type: "boolean" },
      token: { type: "string" },
      battery: { type: "string" },
      unbound: { type: "boolean" },
      recordings: { type: "string" },
    },
  });
  const port = values.port === undefined ? undefined : integerOption("--port", values.port);
  if (port !== undefined && port > 65535) throw new UsageError("--port must be 65535 at most");
  if (values.token !== undefined && values.token.length < 8)
    throw new UsageError("--token needs 8 characters at least");
  const running = await startEmulator({
    ...(port !== undefined && { port }),
    ...(values.token !== undefined && { token: values.token }),
    ...(values.battery !== undefined && {
      batteryLevel: batteryLevel(integerOption("--battery", values.battery), "--battery"),
    }),
    ...(values.recordings !== undefined && {
      recordingSeconds: values.recordings
        .split(",")
        .filter((text) => text !== "")
        .map((text) => recordingSeconds(integerOption("--recordings", text), "--recordings")),
    }),
    lan: values.lan ?? false,
    bound: !values.unbound,
  });
  const stop = (): void => {
    void running.close();
  };
  process.once("SIGINT", stop);
  process.once("SIGTERM", stop);
  const { url, httpUrl, token, lanUrls } = running;
  const line = { url, httpUrl, token, port: running.port, ...(values.lan && { lanUrls }) };
  process.stdout.write(`${JSON.stringify(line)}\n`);
}

const REMOTE_OPTIONS = { url: { type: "string" }, token: { type: "string" } } as const;

/** Takes the HTTP address and also the WebSocket address of the start line. */
async function request(
  { url, token }: { readonly url?: string | undefined; readonly token?: string | undefined },
  path: string,
  body?: unknown,
): Promise<void> {
  if (url === undefined || token === undefined)
    throw new UsageError("--url and --token are needed");
  const base = url.replace(/^ws/, "http");
  if (!/^https?:/.test(base) || !URL.canParse(base)) throw new UsageError("--url is not a URL");
  const response = await fetch(new URL(path, base), {
    headers: { authorization: `Bearer ${token}`, "content-type": "application/json" },
    ...(body !== undefined && { method: "POST", body: JSON.stringify(body) }),
  });
  const text = await response.text();
  if (!response.ok) throw new Error(`the emulator answered ${response.status}: ${text.trim()}`);
  process.stdout.write(text);
}

async function send(args: string[]): Promise<void> {
  const { values, positionals } = parseArgs({
    args,
    options: REMOTE_OPTIONS,
    allowPositionals: true,
  });
  const [method, params = "{}", ...rest] = positionals;
  if (method === undefined || !isEmulatorCommand(method) || rest.length > 0)
    throw new UsageError("send needs one known method and at most one JSON object");
  let parsed: unknown;
  try {
    parsed = JSON.parse(params);
  } catch {
    throw new UsageError("the params are not JSON");
  }
  await request(values, "/api/command", { method, params: parsed });
}

async function status(args: string[]): Promise<void> {
  await request(parseArgs({ args, options: REMOTE_OPTIONS }).values, "/api/status");
}

const ACTIONS = new Map([
  ["serve", serve],
  ["send", send],
  ["status", status],
]);

/** `parseArgs` marks its errors with codes of this form. */
const isArgumentError = (error: Error): boolean =>
  error instanceof UsageError ||
  error instanceof CommandError ||
  ("code" in error && String(error.code).startsWith("ERR_PARSE_ARGS"));

async function main([name, ...args]: string[]): Promise<void> {
  if (name === "--help" || name === "help") {
    process.stdout.write(USAGE);
    return;
  }
  const action = ACTIONS.get(name ?? "");
  if (!action) throw new UsageError(name === undefined ? "an action is needed" : "unknown action");
  await action(args);
}

main(process.argv.slice(2)).catch((error: unknown) => {
  if (!(error instanceof Error)) throw error;
  const isUsage = isArgumentError(error);
  process.stderr.write(`plaud-emulator: ${error.message}\n${isUsage ? `\n${USAGE}` : ""}`);
  process.exitCode = isUsage ? 2 : 1;
});
