import { expect, it } from "vite-plus/test";
import {
  type ClientMessage,
  type ServerMessage,
  encodeMessage,
  parseClientMessage,
  parseServerMessage,
} from "../src/wire.js";

const target = { connectionId: "c", service: "s", characteristic: "x" };
const data = Uint8Array.of(0, 255, 7);

const clientMessages: ClientMessage[] = [
  { type: "scan_start", requestId: 0 },
  { type: "scan_stop", requestId: 1 },
  { type: "connect", requestId: 2, deviceId: "d" },
  { type: "disconnect", requestId: 3, connectionId: "c" },
  { type: "subscribe", requestId: 4, ...target, enable: true },
  { type: "write", requestId: 5, ...target, data },
  { type: "request_mtu", requestId: 6, connectionId: "c", mtu: 517 },
];
const serverMessages: ServerMessage[] = [
  { type: "response", requestId: 1, command: "connect", connectionId: "c", mtu: 23 },
  { type: "response", requestId: 2, command: "request_mtu", mtu: 100 },
  { type: "response", requestId: 3, command: "write" },
  { type: "error", requestId: null, code: "bad_message", message: "m" },
  { type: "advertisement", deviceId: "d", manufacturerData: data },
  { type: "notification", ...target, data },
  { type: "disconnected", connectionId: "c", reason: "r" },
];

it.each(clientMessages)("carries the client message $type", (message) => {
  expect(parseClientMessage(encodeMessage(message))).toEqual({ ok: true, message });
});

it.each(serverMessages)("carries the server message $type", (message) => {
  expect(parseServerMessage(encodeMessage(message))).toEqual({ ok: true, message });
});

it("writes bytes as base64", () => {
  expect(JSON.parse(encodeMessage(clientMessages[5]!))).toEqual({
    type: "write",
    requestId: 5,
    ...target,
    data: "AP8H",
  });
});

const damaged: [name: string, text: string, requestId: number | null][] = [
  ["text without JSON", "{", null],
  ["an array", "[]", null],
  ["no request id", '{"type":"scan_start"}', null],
  ["a fraction as request id", '{"type":"scan_start","requestId":1.5}', null],
  ["an unknown type", '{"type":"read","requestId":1}', 1],
  ["a missing field", '{"type":"connect","requestId":2}', 2],
  ["an MTU below 23", '{"type":"request_mtu","requestId":3,"connectionId":"c","mtu":22}', 3],
];
it.each(damaged)("rejects %s", (_name, text, requestId) => {
  expect(parseClientMessage(text)).toMatchObject({ ok: false, requestId });
});

it.each(["AP8", "AP9=", "AP8H\n", "A-8H", "*"])("rejects %j as base64", (text) => {
  const message = JSON.stringify({ type: "write", requestId: 4, ...target, data: text });
  expect(parseClientMessage(message)).toMatchObject({ ok: false, requestId: 4 });
});

it("rejects damaged server messages", () => {
  for (const message of [
    { type: "response", requestId: 1, command: "read" },
    { type: "response", requestId: 1, command: "connect", mtu: 23 },
    { type: "error", requestId: 1, code: "other", message: "" },
    { type: "notification", ...target, data: "*" },
  ])
    expect(parseServerMessage(JSON.stringify(message))).toMatchObject({ ok: false });
});
