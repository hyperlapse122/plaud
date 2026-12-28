import { base64ToBytes, bytesToBase64 } from "@hyperlapse122/plaud-protocol";

/** Messages above this size close the socket. */
export const MAX_MESSAGE_BYTES = 64 * 1024;
export const MIN_MTU = 23;
export const MAX_MTU = 517;
/** A write or a notification carries this many bytes less than the MTU. */
export const ATT_HEADER_SIZE = 3;

const ERROR_CODES = [
  "bad_message",
  /** The id names no device, or a phone is connected to it. */
  "device_unavailable",
  /** The connection ended, or it belongs to another socket. */
  "stale_connection",
  "unknown_characteristic",
  "mtu_exceeded",
  "internal",
] as const;
export type WireErrorCode = (typeof ERROR_CODES)[number];

/** The app sends these as JSON text. `Uint8Array` values are base64 there. */
export type ClientMessage = { readonly requestId: number } & (
  | { readonly type: "scan_start" }
  | { readonly type: "scan_stop" }
  | { readonly type: "connect"; readonly deviceId: string }
  | { readonly type: "disconnect"; readonly connectionId: string }
  | {
      readonly type: "subscribe";
      readonly connectionId: string;
      readonly service: string;
      readonly characteristic: string;
      readonly enable: boolean;
    }
  | {
      readonly type: "write";
      readonly connectionId: string;
      readonly service: string;
      readonly characteristic: string;
      readonly data: Uint8Array;
    }
  | { readonly type: "request_mtu"; readonly connectionId: string; readonly mtu: number }
);

export type ResponseMessage = { readonly type: "response"; readonly requestId: number } & (
  | { readonly command: "connect"; readonly connectionId: string; readonly mtu: number }
  | { readonly command: "request_mtu"; readonly mtu: number }
  | { readonly command: "scan_start" | "scan_stop" | "disconnect" | "subscribe" | "write" }
);

export type ServerMessage =
  | ResponseMessage
  | {
      readonly type: "error";
      /** Null when the message was too damaged to have one. */
      readonly requestId: number | null;
      readonly code: WireErrorCode;
      readonly message: string;
    }
  /** The manufacturer data starts with the company id. */
  | {
      readonly type: "advertisement";
      readonly deviceId: string;
      readonly manufacturerData: Uint8Array;
    }
  | {
      readonly type: "notification";
      readonly connectionId: string;
      readonly service: string;
      readonly characteristic: string;
      readonly data: Uint8Array;
    }
  | { readonly type: "disconnected"; readonly connectionId: string; readonly reason: string };

export type Parsed<Message> =
  | { readonly ok: true; readonly message: Message }
  | { readonly ok: false; readonly requestId: number | null; readonly problem: string };

export const encodeMessage = (message: ClientMessage | ServerMessage): string =>
  JSON.stringify(message, (_key, value: unknown) =>
    value instanceof Uint8Array ? bytesToBase64(value) : value,
  );

class FieldError extends Error {}

/** Typed access to the fields of a JSON object. A field of a wrong type throws. */
class Fields {
  private constructor(private readonly values: Readonly<Record<string, unknown>>) {}

  static read(json: string): Fields {
    let value: unknown;
    try {
      value = JSON.parse(json);
    } catch {
      throw new FieldError("the message is not JSON");
    }
    if (typeof value !== "object" || value === null || Array.isArray(value))
      throw new FieldError("the message is not an object");
    return new Fields({ ...value });
  }

  get requestId(): number | null {
    const value = this.values.requestId;
    return typeof value === "number" && Number.isSafeInteger(value) && value >= 0 ? value : null;
  }

  requiredRequestId(): number {
    return this.requestId ?? this.fail("requestId", "an integer from 0");
  }

  text(name: string): string {
    const value = this.values[name];
    return typeof value === "string" ? value : this.fail(name, "a string");
  }

  flag(name: string): boolean {
    const value = this.values[name];
    return typeof value === "boolean" ? value : this.fail(name, "a boolean");
  }

  mtu(): number {
    const value = this.values.mtu;
    return typeof value === "number" &&
      Number.isInteger(value) &&
      value >= MIN_MTU &&
      value <= MAX_MTU
      ? value
      : this.fail("mtu", `an integer from ${MIN_MTU} to ${MAX_MTU}`);
  }

  bytes(name: string): Uint8Array {
    const text = this.text(name);
    try {
      const bytes = base64ToBytes(text);
      if (bytesToBase64(bytes) === text) return bytes;
    } catch {
      // Falls through to the common error.
    }
    return this.fail(name, "canonical base64");
  }

  errorCode(): WireErrorCode {
    const code = this.text("code");
    return ERROR_CODES.find((known) => known === code) ?? this.fail("code", "a known error code");
  }

  private fail(name: string, expected: string): never {
    throw new FieldError(`${name} must be ${expected}`);
  }
}

function parse<Message>(json: string, read: (fields: Fields) => Message): Parsed<Message> {
  let requestId: number | null = null;
  try {
    const fields = Fields.read(json);
    ({ requestId } = fields);
    return { ok: true, message: read(fields) };
  } catch (error) {
    if (!(error instanceof FieldError)) throw error;
    return { ok: false, requestId, problem: error.message };
  }
}

export const parseClientMessage = (json: string): Parsed<ClientMessage> =>
  parse(json, (fields) => {
    const requestId = fields.requiredRequestId();
    const type = fields.text("type");
    switch (type) {
      case "scan_start":
      case "scan_stop":
        return { type, requestId };
      case "connect":
        return { type, requestId, deviceId: fields.text("deviceId") };
      case "disconnect":
        return { type, requestId, connectionId: fields.text("connectionId") };
      case "subscribe":
        return {
          type,
          requestId,
          connectionId: fields.text("connectionId"),
          service: fields.text("service"),
          characteristic: fields.text("characteristic"),
          enable: fields.flag("enable"),
        };
      case "write":
        return {
          type,
          requestId,
          connectionId: fields.text("connectionId"),
          service: fields.text("service"),
          characteristic: fields.text("characteristic"),
          data: fields.bytes("data"),
        };
      case "request_mtu":
        return {
          type,
          requestId,
          connectionId: fields.text("connectionId"),
          mtu: fields.mtu(),
        };
      default:
        throw new FieldError("the message has an unknown type");
    }
  });

function readResponse(fields: Fields): ResponseMessage {
  const type = "response";
  const requestId = fields.requiredRequestId();
  const command = fields.text("command");
  switch (command) {
    case "connect":
      return {
        type,
        requestId,
        command,
        connectionId: fields.text("connectionId"),
        mtu: fields.mtu(),
      };
    case "request_mtu":
      return { type, requestId, command, mtu: fields.mtu() };
    case "scan_start":
    case "scan_stop":
    case "disconnect":
    case "subscribe":
    case "write":
      return { type, requestId, command };
    default:
      throw new FieldError("the response has an unknown command");
  }
}

export const parseServerMessage = (json: string): Parsed<ServerMessage> =>
  parse(json, (fields) => {
    const type = fields.text("type");
    switch (type) {
      case "response":
        return readResponse(fields);
      case "error":
        return {
          type,
          requestId: fields.requestId,
          code: fields.errorCode(),
          message: fields.text("message"),
        };
      case "advertisement":
        return {
          type,
          deviceId: fields.text("deviceId"),
          manufacturerData: fields.bytes("manufacturerData"),
        };
      case "notification":
        return {
          type,
          connectionId: fields.text("connectionId"),
          service: fields.text("service"),
          characteristic: fields.text("characteristic"),
          data: fields.bytes("data"),
        };
      case "disconnected":
        return {
          type,
          connectionId: fields.text("connectionId"),
          reason: fields.text("reason"),
        };
      default:
        throw new FieldError("the message has an unknown type");
    }
  });
