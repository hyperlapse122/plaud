import { createHash, randomBytes, timingSafeEqual } from "node:crypto";
import { type IncomingMessage, type Server, type ServerResponse, createServer } from "node:http";
import { type AddressInfo, connect } from "node:net";
import { networkInterfaces } from "node:os";
import type { Duplex } from "node:stream";
import type { NoteProCredentials, Radio } from "@hyperlapse122/plaud-protocol";
import { SimulatedNotePro } from "@hyperlapse122/plaud-protocol/simulator";
import { WebSocketServer } from "ws";
import { GattBridge } from "./bridge.js";
import { createEmulatorRadio } from "./client.js";
import { CommandError } from "./commands.js";
import { NoteProEmulator, type NoteProEmulatorOptions } from "./emulator.js";
import { MAX_MESSAGE_BYTES } from "./wire.js";

export const DEFAULT_PORT = 47821;
const LOOPBACK = "127.0.0.1";
const GATT_PATH = "/gatt";
const MAX_BODY_BYTES = 64 * 1024;
const MIN_TOKEN_LENGTH = 8;
const STREAM_KEEPALIVE_MS = 15_000;

export interface StartEmulatorOptions extends NoteProEmulatorOptions {
  /** 0 picks a free port. Without a value it is 47821, or a free port when that one is taken. */
  readonly port?: number;
  /** Also accepts devices of the local network. The default is this computer only. */
  readonly lan?: boolean;
  /** 8 characters at least. The default is a new random one. */
  readonly token?: string;
}

export interface RunningEmulator {
  /** The WebSocket address for `createEmulatorRadio`. */
  readonly url: string;
  readonly httpUrl: string;
  readonly port: number;
  readonly token: string;
  /** WebSocket addresses for other devices. Empty without `lan`. */
  readonly lanUrls: readonly string[];
  readonly emulator: NoteProEmulator;
  /** Synthetic values that the emulated device accepts. */
  readonly credentials: NoteProCredentials;
  /** A radio that reaches this emulator over its WebSocket. */
  radio(): Radio;
  close(): Promise<void>;
}

class HttpError extends Error {
  constructor(
    readonly status: number,
    message: string,
  ) {
    super(message);
  }
}

const digest = (text: string): Buffer => createHash("sha256").update(text).digest();

/** Each token of a request must be right, and there must be one. */
function createTokenCheck(token: string): (request: IncomingMessage, url: URL) => boolean {
  const expected = digest(token);
  return ({ headers }, url) => {
    const given = url.searchParams.getAll("token");
    if (headers.authorization !== undefined)
      given.push(/^Bearer (.+)$/i.exec(headers.authorization)?.[1] ?? "");
    return (
      given.length > 0 && given.every((candidate) => timingSafeEqual(digest(candidate), expected))
    );
  };
}

/**
 * The host of a request plays no part, because the token alone opens the emulator. A target that is no URL, such as
 * `//`, counts as `/`, which has no endpoint.
 */
function urlOf({ url = "/" }: IncomingMessage): URL {
  const base = `http://${LOOPBACK}`;
  return new URL(URL.canParse(url, base) ? url : "/", base);
}

async function readBody(request: IncomingMessage): Promise<string> {
  const chunks: Buffer[] = [];
  let size = 0;
  for await (const chunk of request as AsyncIterable<Buffer>) {
    size += chunk.length;
    if (size > MAX_BODY_BYTES) throw new HttpError(413, "the body is too large");
    chunks.push(chunk);
  }
  return Buffer.concat(chunks).toString("utf8");
}

async function readCommand(
  request: IncomingMessage,
): Promise<{ readonly method: string; readonly params: unknown }> {
  let body: unknown;
  const text = await readBody(request);
  try {
    body = JSON.parse(text);
  } catch {
    throw new HttpError(400, "the body is not JSON");
  }
  if (typeof body !== "object" || body === null || !("method" in body))
    throw new HttpError(400, "the body needs a method");
  if (typeof body.method !== "string") throw new HttpError(400, "method must be a string");
  return { method: body.method, params: "params" in body ? body.params : {} };
}

function sinceOf(url: URL, lastEventId?: string | string[]): number {
  const text =
    (typeof lastEventId === "string" ? lastEventId : null) ?? url.searchParams.get("since");
  if (text === null) return 0;
  if (!/^\d{1,15}$/.test(text)) throw new HttpError(400, "since must be an integer from 0");
  return Number(text);
}

function sendJson(response: ServerResponse, status: number, body: unknown): void {
  response.writeHead(status, { "content-type": "application/json", "cache-control": "no-store" });
  response.end(`${JSON.stringify(body)}\n`);
}

/** Server-sent events: first the log after `since`, then each new event. */
function streamEvents(emulator: NoteProEmulator, response: ServerResponse, since: number): void {
  response.writeHead(200, { "content-type": "text/event-stream", "cache-control": "no-store" });
  response.write(": open\n\n");
  const write = (event: { readonly seq: number }): void => {
    // A reader that stopped reading can continue from its last event later.
    if (response.writableLength > MAX_MESSAGE_BYTES * 16) response.destroy();
    else response.write(`id: ${event.seq}\ndata: ${JSON.stringify(event)}\n\n`);
  };
  emulator.events(since).forEach(write);
  const stopEvents = emulator.onEvent(write);
  const keepalive = setInterval(() => response.write(": \n\n"), STREAM_KEEPALIVE_MS).unref();
  response.on("close", () => {
    stopEvents();
    clearInterval(keepalive);
  });
}

type Route = (
  emulator: NoteProEmulator,
  request: IncomingMessage,
  response: ServerResponse,
  url: URL,
) => void | Promise<void>;

const ROUTES = new Map<string, Route>([
  ["GET /api/status", (emulator, _request, response) => sendJson(response, 200, emulator.status())],
  [
    "GET /api/events",
    (emulator, _request, response, url) =>
      sendJson(response, 200, { events: emulator.events(sinceOf(url)) }),
  ],
  [
    "GET /api/stream",
    (emulator, request, response, url) =>
      streamEvents(emulator, response, sinceOf(url, request.headers["last-event-id"])),
  ],
  [
    "POST /api/command",
    async (emulator, request, response) => {
      const { method, params } = await readCommand(request);
      const result = emulator.execute(method, params);
      sendJson(response, 200, { result, status: emulator.status() });
    },
  ],
]);

function refuseUpgrade(socket: Duplex, status: string): void {
  // The server does not track this socket any more, so a client that keeps it open would hold up the end.
  socket.end(`HTTP/1.1 ${status}\r\nConnection: close\r\nContent-Length: 0\r\n\r\n`, () =>
    socket.destroy(),
  );
}

/** Some systems let two servers use one port when their addresses differ, so a free address proves nothing. */
const isPortAnswering = (port: number): Promise<boolean> =>
  new Promise((resolve) => {
    const socket = connect({ port, host: LOOPBACK });
    const finish = (isAnswering: boolean) => () => {
      socket.destroy();
      resolve(isAnswering);
    };
    socket.once("connect", finish(true)).once("error", finish(false));
  });

async function listen(server: Server, port: number, isLan: boolean): Promise<void> {
  if (port !== 0 && (await isPortAnswering(port)))
    throw Object.assign(new Error(`port ${port} is taken`), { code: "EADDRINUSE" });
  await new Promise<void>((resolve, reject) => {
    server.once("error", reject);
    server.listen({ port, ...(!isLan && { host: LOOPBACK }) }, () => {
      server.off("error", reject);
      resolve();
    });
  });
}

const isPortTaken = (error: unknown): boolean =>
  error instanceof Error && "code" in error && error.code === "EADDRINUSE";

const lanAddresses = (): string[] =>
  Object.values(networkInterfaces())
    .flatMap((addresses) => addresses ?? [])
    .filter(({ family, internal }) => family === "IPv4" && !internal)
    .map(({ address }) => address);

/** Starts an emulated Note Pro with its HTTP API and its WebSocket for raw Bluetooth data. */
export async function startEmulator(options: StartEmulatorOptions = {}): Promise<RunningEmulator> {
  const {
    port: wantedPort,
    lan: isLan = false,
    // Hex, because a token that starts with `-` looks like an option on the command line.
    token = randomBytes(24).toString("hex"),
    ...deviceOptions
  } = options;
  if (token.length < MIN_TOKEN_LENGTH)
    throw new RangeError(`the token needs ${MIN_TOKEN_LENGTH} characters at least`);
  const emulator = new NoteProEmulator(deviceOptions);
  const isAllowed = createTokenCheck(token);

  const server = createServer((request, response) => {
    const respond = async (): Promise<void> => {
      const url = urlOf(request);
      if (!isAllowed(request, url)) throw new HttpError(401, "the token is missing or wrong");
      const route = ROUTES.get(`${request.method} ${url.pathname}`);
      if (!route) throw new HttpError(404, "no such endpoint");
      await route(emulator, request, response, url);
    };
    respond().catch((error: unknown) => {
      if (response.headersSent) return response.destroy();
      const status =
        error instanceof HttpError ? error.status : error instanceof CommandError ? 400 : 500;
      const message = status === 500 ? "the emulator failed" : (error as Error).message;
      // The rest of a refused body stays unread.
      if (!request.complete) response.setHeader("connection", "close");
      sendJson(response, status, { error: message });
    });
  });
  const sockets = new WebSocketServer({
    noServer: true,
    maxPayload: MAX_MESSAGE_BYTES,
    perMessageDeflate: false,
  });

  try {
    await listen(server, wantedPort ?? DEFAULT_PORT, isLan);
  } catch (error) {
    if (wantedPort !== undefined || !isPortTaken(error)) throw error;
    await listen(server, 0, isLan);
  }

  const bridge = new GattBridge(emulator);
  server.on("upgrade", (request, socket, head) => {
    socket.on("error", () => socket.destroy());
    const url = urlOf(request);
    if (!isAllowed(request, url)) return refuseUpgrade(socket, "401 Unauthorized");
    if (url.pathname !== GATT_PATH) return refuseUpgrade(socket, "404 Not Found");
    sockets.handleUpgrade(request, socket, head, (webSocket) => bridge.accept(webSocket));
  });

  const { port } = server.address() as AddressInfo;
  const url = `ws://${LOOPBACK}:${port}${GATT_PATH}`;
  let closing: Promise<void> | null = null;
  return {
    url,
    httpUrl: `http://${LOOPBACK}:${port}`,
    port,
    token,
    lanUrls: isLan ? lanAddresses().map((address) => `ws://${address}:${port}${GATT_PATH}`) : [],
    emulator,
    credentials: SimulatedNotePro.credentials,
    radio: () => createEmulatorRadio({ url, token }),
    close: () =>
      (closing ??= new Promise((resolve) => {
        emulator.device.dropLink();
        bridge.close();
        server.close(() => resolve());
        server.closeAllConnections();
      })),
  };
}
