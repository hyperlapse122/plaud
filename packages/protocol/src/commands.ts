import {
  asciiBytes,
  concatBytes,
  readU16,
  readU32,
  readU64,
  readU8,
  u16,
  u32,
  u8,
  utf8Encode,
  zeroEndedText,
} from "./bytes.js";

const FRAME_COMMAND = 1;
const FRAME_FILE_DATA = 2;
/** Frame type u8 and command id u16. All offsets of the parsers count from the frame type. */
const FRAME_HEADER_SIZE = 3;
const MAX_FRAME_SIZE = 255;
export const MAX_DEVICE_NAME_BYTES = 31;

export function encodeFrame(command: number, payload: Uint8Array = new Uint8Array()): Uint8Array {
  const frame = concatBytes(u8(FRAME_COMMAND), u16(command), payload);
  if (frame.length > MAX_FRAME_SIZE) throw new RangeError(`the frame has ${frame.length} bytes`);
  return frame;
}

/** The command id of a frame, or null for file data and anything else. */
export function commandOf(frame: Uint8Array): number | null {
  return frame.length >= FRAME_HEADER_SIZE && frame[0] === FRAME_COMMAND ? readU16(frame, 1) : null;
}

export const payloadOf = (frame: Uint8Array): Uint8Array => frame.slice(FRAME_HEADER_SIZE);

/** One request with its reply. `response` is null when the device sends none. */
export interface DeviceCommand<
  Args extends readonly unknown[],
  Result,
  Response extends number | null = number | null,
> {
  readonly request: number;
  readonly response: Response;
  readonly encode: (...args: Args) => Uint8Array;
  readonly parse: (frame: Uint8Array) => Result;
}

function command<Args extends readonly unknown[], Result, Response extends number | null>(
  request: number,
  response: Response,
  encode: (...args: Args) => Uint8Array,
  minimumReplySize: number,
  parse: (frame: Uint8Array) => Result,
): DeviceCommand<Args, Result, Response> {
  return {
    request,
    response,
    encode,
    parse: (frame) => {
      if (frame.length < minimumReplySize) {
        throw new RangeError(
          `the reply to command ${request} has ${frame.length} bytes, expected ${minimumReplySize}`,
        );
      }
      return parse(frame);
    },
  };
}

const nothing = (): Uint8Array => new Uint8Array();
const signedByte = (value: number): number => (value > 127 ? value - 256 : value);

const recordStatus = (frame: Uint8Array) => ({
  sessionId: readU32(frame, 3),
  /** Size of the file so far. */
  fileSize: readU32(frame, 7),
  /** 0 is success. */
  status: readU8(frame, 11),
});

export interface HandshakeInfo {
  readonly status: number;
  readonly protocolVersion: number;
  readonly timezoneMinutes: number;
  /** For example `V67585`. */
  readonly version: string;
  readonly versionCode: number;
}

export interface RecordingEntry {
  /** Start of the recording in Unix seconds. */
  readonly sessionId: number;
  readonly size: number;
}

const LIST_ENTRY_SIZE = 10;

function parseRecordingList(frame: Uint8Array) {
  const entries: RecordingEntry[] = [];
  for (let offset = 11; offset + LIST_ENTRY_SIZE <= frame.length; offset += LIST_ENTRY_SIZE) {
    entries.push({ sessionId: readU32(frame, offset), size: readU32(frame, offset + 4) });
  }
  return {
    total: readU16(frame, 7),
    /** Position of the first entry of this packet in the whole list. */
    index: readU16(frame, 9),
    entries,
  };
}

export const Setting = {
  FIND_MY: 27,
  BATTERY_MODE: 32,
  BEACON: 49,
} as const;

const READ = 1;
const WRITE = 2;

const parseSetting = (frame: Uint8Array) => ({
  setting: readU16(frame, 3),
  value: readU32(frame, 5),
});

/** The commands of a Note Pro that this SDK uses. */
export const DeviceCommands = {
  /** `accountId` is the account that the device belongs to. */
  handshake: command(
    1,
    1,
    (accountId: string) =>
      concatBytes(Uint8Array.of(2, 0, 0), asciiBytes(accountId.padEnd(32, "0").slice(0, 32))),
    16,
    (frame): HandshakeInfo => {
      const versionCode = readU16(frame, 13) + readU8(frame, 15) * 0x10000;
      return {
        status: readU8(frame, 3),
        protocolVersion: readU16(frame, 4),
        timezoneMinutes: signedByte(readU8(frame, 6)) * 60 + signedByte(readU8(frame, 7)),
        version: `${String.fromCharCode(readU8(frame, 12))}${String(versionCode).padStart(4, "0")}`,
        versionCode,
      };
    },
  ),
  getState: command(3, 3, nothing, 16, (frame) => ({
    /** The recording that runs or is paused, or 0. */
    sessionId: readU32(frame, 11),
    /** 1 when the device can take part in Find My, 3 when it cannot. */
    findMyToken: readU8(frame, 15),
  })),
  syncTime: command(
    4,
    4,
    (epochSeconds: number, timezoneMinutes: number) =>
      concatBytes(
        u32(epochSeconds),
        u8(Math.trunc(timezoneMinutes / 60)),
        u8(timezoneMinutes % 60),
      ),
    7,
    (frame) => ({ epochSeconds: readU32(frame, 3) }),
  ),
  getStorage: command(6, 6, nothing, 19, (frame) => ({
    freeBytes: readU64(frame, 3),
    totalBytes: readU64(frame, 11),
  })),
  readSetting: command(
    8,
    8,
    (setting: number) => concatBytes(u8(READ), u16(setting)),
    9,
    parseSetting,
  ),
  /** The reply has the value that the device now uses. */
  writeSetting: command(
    8,
    8,
    (setting: number, value: number) => concatBytes(u8(WRITE), u16(setting), u32(value)),
    9,
    parseSetting,
  ),
  getBattery: command(9, 9, nothing, 5, (frame) => ({
    charging: readU8(frame, 3) === 1,
    level: readU8(frame, 4),
  })),
  startRecording: command(20, 20, () => Uint8Array.of(1, 0), 12, recordStatus),
  pauseRecording: command(
    21,
    21,
    (sessionId: number) => concatBytes(u32(sessionId), u8(0)),
    12,
    recordStatus,
  ),
  /** The file is shorter than at the pause, because the device drops the last block. */
  resumeRecording: command(
    22,
    22,
    (sessionId: number) => concatBytes(u32(sessionId), u8(0)),
    12,
    recordStatus,
  ),
  stopRecording: command(
    23,
    23,
    () => Uint8Array.of(1, 0),
    13,
    (frame) => ({
      sessionId: readU32(frame, 3),
      fileSize: readU32(frame, 9),
    }),
  ),
  /** Lists all finished recordings. `requestId` comes back in the reply. */
  listRecordings: command(
    26,
    26,
    (requestId: number) => concatBytes(u32(requestId), u32(0), u8(0)),
    11,
    parseRecordingList,
  ),
  /** The device sends the bytes from `start` up to `end`. */
  startTransfer: command(
    28,
    28,
    (sessionId: number, start: number, end: number) =>
      concatBytes(u32(sessionId), u32(start), u32(end)),
    8,
    (frame) => ({ sessionId: readU32(frame, 3), status: readU8(frame, 7) }),
  ),
  stopTransfer: command(29, 30, nothing, FRAME_HEADER_SIZE, () => undefined),
  /** Moves a recording to the trash of the device. */
  deleteRecording: command(
    30,
    31,
    (sessionId: number) => u32(sessionId),
    8,
    (frame) => ({
      sessionId: readU32(frame, 3),
      status: readU8(frame, 7),
    }),
  ),
  /** Works at the next connection of a cable. The device cannot report the current value. */
  setUsbDisk: command(
    103,
    103,
    (on: boolean) => u8(on ? 0 : 1),
    4,
    (frame) => ({ on: readU8(frame, 3) === 0 }),
  ),
  setDeviceName: command(
    107,
    108,
    (name: string) => {
      const bytes = utf8Encode(name);
      if (bytes.length > MAX_DEVICE_NAME_BYTES)
        throw new RangeError(`the name exceeds ${MAX_DEVICE_NAME_BYTES} bytes`);
      return concatBytes(bytes, new Uint8Array(MAX_DEVICE_NAME_BYTES + 1 - bytes.length));
    },
    FRAME_HEADER_SIZE,
    (frame) => zeroEndedText(frame, FRAME_HEADER_SIZE),
  ),
  getDeviceName: command(108, 108, nothing, FRAME_HEADER_SIZE, (frame) =>
    zeroEndedText(frame, FRAME_HEADER_SIZE),
  ),
  /** Removes the Find My pairing. The device restarts and sends no reply. */
  resetFindMy: command(128, null, nothing, 0, () => undefined),
} as const;

/** Frames that the device sends without a request. */
export const DevicePush = {
  EVENT: 19,
  TRANSFER_DONE: 29,
  FEATURES: 138,
} as const;

/** The device closes the connection when it gets no answer to `DevicePush.FEATURES`. */
export const featuresAnswer = (): Uint8Array =>
  encodeFrame(DevicePush.FEATURES, Uint8Array.of(0xff, 8));

/** The answer to an event, or null when the device wants none. */
export function eventAnswer(event: Uint8Array): Uint8Array | null {
  return readU8(event, 7) === 1 ? encodeFrame(DevicePush.EVENT, event.slice(3, 7)) : null;
}

export type FilePacket =
  | {
      readonly kind: "data";
      readonly sessionId: number;
      readonly offset: number;
      readonly data: Uint8Array;
    }
  /** Follows the last data. `isComplete` is false when the device stopped the transfer. */
  | { readonly kind: "end"; readonly isComplete: boolean }
  | { readonly kind: "done"; readonly sessionId: number };

const NO_OFFSET = 0xffffffff;
const END_COMPLETE = 1;
const END_ABORTED = 2;

/** A packet of a file transfer, or null for another or incomplete frame. */
export function parseFilePacket(frame: Uint8Array): FilePacket | null {
  if (commandOf(frame) === DevicePush.TRANSFER_DONE)
    return frame.length < 7 ? null : { kind: "done", sessionId: readU32(frame, 3) };
  if (frame[0] !== FRAME_FILE_DATA || frame.length < 10) return null;
  const length = readU8(frame, 9);
  if (frame.length < 10 + length) return null;
  const offset = readU32(frame, 5);
  if (offset === NO_OFFSET)
    return length === 1 ? { kind: "end", isComplete: readU8(frame, 10) === END_COMPLETE } : null;
  return {
    kind: "data",
    sessionId: readU32(frame, 1),
    offset,
    data: frame.slice(10, 10 + length),
  };
}

/** What a device sends for one file packet. For simulators and tests. */
export function encodeFilePacket(packet: FilePacket): Uint8Array {
  switch (packet.kind) {
    case "data":
      return concatBytes(
        u8(FRAME_FILE_DATA),
        u32(packet.sessionId),
        u32(packet.offset),
        u8(packet.data.length),
        packet.data,
      );
    case "end":
      return concatBytes(
        u8(FRAME_FILE_DATA),
        u32(0),
        u32(NO_OFFSET),
        u8(1),
        u8(packet.isComplete ? END_COMPLETE : END_ABORTED),
      );
    case "done":
      return encodeFrame(DevicePush.TRANSFER_DONE, concatBytes(u32(packet.sessionId), u16(0xffff)));
  }
}
