import { describe, expect, it } from "vite-plus/test";
import {
  DeviceCommands as C,
  asciiBytes,
  buildKeyPackets,
  concatBytes,
  crc16,
  encodeNoteProAdvertisement,
  encodeFilePacket,
  encodeFrame,
  eventAnswer,
  hexBytes,
  joinKeyPackets,
  parseFilePacket,
  readNoteProAdvertisement,
  readU64,
  u16,
  u32,
  u64,
  u8,
  utf8Decode,
  utf8Encode,
} from "../src/index.js";

const bytes = (hex: string) => Uint8Array.from(Buffer.from(hex, "hex"));

describe("bytes", () => {
  it("writes and reads integers of 64 bits", () => {
    expect(hexBytes(u64(62_541_529_088))).toBe(
      Buffer.from(new BigUint64Array([62_541_529_088n]).buffer).toString("hex"),
    );
    expect(readU64(u64(2 ** 53 - 1), 0)).toBe(2 ** 53 - 1);
  });

  it("matches the UTF-8 of Node and drops a cut-off character", () => {
    const text = "aé가😀";
    expect(Buffer.from(utf8Encode(text))).toEqual(Buffer.from(text));
    expect(utf8Decode(utf8Encode(text))).toBe(text);
    expect(utf8Decode(utf8Encode(text).slice(0, -1))).toBe("aé가");
  });
});

it("computes the check value of CRC-16/CCITT-FALSE, also in parts", () => {
  expect(crc16(asciiBytes("123456789"))).toBe(0x29b1);
  expect(crc16(asciiBytes("6789"), crc16(asciiBytes("12345")))).toBe(0x29b1);
});

describe("requests", () => {
  it.each([
    ["handshake", C.handshake.encode("ab"), `0200006162${"30".repeat(30)}`],
    ["syncTime with a negative offset", C.syncTime.encode(1, -210), "01000000fde2"],
    ["readSetting", C.readSetting.encode(27), "011b00"],
    ["writeSetting", C.writeSetting.encode(32, 2), "02200002000000"],
    ["pauseRecording", C.pauseRecording.encode(0x01020304), "0403020100"],
    ["startTransfer", C.startTransfer.encode(1, 2, 3), "010000000200000003000000"],
    ["setUsbDisk", C.setUsbDisk.encode(true), "00"],
    ["setDeviceName", C.setDeviceName.encode("가"), `eab080${"00".repeat(29)}`],
  ])("%s", (_name, payload, expected) => {
    expect(hexBytes(payload)).toBe(expected);
  });

  it("rejects a name that the device cannot store", () => {
    expect(() => C.setDeviceName.encode("가".repeat(11))).toThrow(/31 bytes/);
  });
});

describe("replies", () => {
  it("reads the handshake", () => {
    const payload = concatBytes(
      u8(0),
      u16(20),
      u8(0xfb),
      u8(0xe2),
      bytes("01010001"),
      asciiBytes("V"),
      bytes("010801"),
    );
    expect(C.handshake.parse(encodeFrame(1, payload))).toEqual({
      status: 0,
      protocolVersion: 20,
      timezoneMinutes: -330,
      version: "V67585",
      versionCode: 67585,
    });
  });

  it("reads the state of recordings", () => {
    expect(C.pauseRecording.parse(bytes("01150000d2496b001600000001"))).toEqual({
      sessionId: 1800000000,
      fileSize: 5632,
      status: 0,
    });
    expect(C.stopRecording.parse(bytes("01170000d2496b020100220000"))).toEqual({
      sessionId: 1800000000,
      fileSize: 8704,
    });
  });

  it("reads the recording list", () => {
    expect(C.listRecordings.parse(bytes("011a00010000000100000000d2496b00f80e000100"))).toEqual({
      total: 1,
      index: 0,
      entries: [{ sessionId: 1800000000, size: 980992 }],
    });
  });

  it("rejects a reply that is cut off", () => {
    expect(() => C.getBattery.parse(encodeFrame(9))).toThrow(/expected 5/);
  });

  it("rejects state replies missing their last documented field", () => {
    expect(() => C.getState.parse(bytes("010300000000000000000000000000"))).toThrow(/expected 16/);
  });

  it("rejects stop replies missing their last documented field", () => {
    expect(() => C.stopRecording.parse(bytes("01170000d2496b00"))).toThrow(/expected 13/);
  });

  it("decodes independently specified state and stop frames", () => {
    expect(C.getState.parse(bytes("010300000000000000000000d2496b01"))).toEqual({
      sessionId: 1800000000,
      findMyToken: 1,
    });
    expect(C.stopRecording.parse(bytes("01170000d2496b020100220000"))).toEqual({
      sessionId: 1800000000,
      fileSize: 8704,
    });
  });
});

it("answers only events that ask for it", () => {
  const event = (wanted: number) =>
    encodeFrame(19, concatBytes(u16(3), u16(12), u8(wanted), new Uint8Array(3)));
  expect(eventAnswer(event(1))).toEqual(encodeFrame(19, concatBytes(u16(3), u16(12))));
  expect(eventAnswer(event(0))).toBeNull();
});

it("reads what it writes for each kind of file packet", () => {
  const packets = [
    { kind: "data", sessionId: 7, offset: 208, data: Uint8Array.of(1, 2, 3) },
    { kind: "end", isComplete: true },
    { kind: "end", isComplete: false },
    { kind: "done", sessionId: 7 },
  ] as const;
  for (const packet of packets) expect(parseFilePacket(encodeFilePacket(packet))).toEqual(packet);
  expect(parseFilePacket(encodeFrame(9))).toBeNull();
});

it("joins key packets in any order and reports a missing one", () => {
  const data = Uint8Array.from({ length: 256 }, (_, index) => index);
  const packets = buildKeyPackets(0xfe12, data);
  expect(packets.map((packet) => packet.length)).toEqual([104, 104, 60]);
  expect(joinKeyPackets(packets.toReversed())).toEqual(data);
  expect(() => joinKeyPackets(packets.slice(1))).toThrow(/missing/);
});

describe("advertisement", () => {
  const data = (bound: number) =>
    concatBytes(
      u16(0x5d),
      u8(2),
      u16(881),
      u8(4),
      asciiBytes("V"),
      bytes("010801"),
      u8(8),
      bytes("8810000000000001"),
      u8(0x44),
      u16(20),
      u8(4),
      u8(1),
      u8(bound),
    );

  it("reads a Note Pro", () => {
    expect(readNoteProAdvertisement(data(1))).toEqual({
      serial: "8810000000000001",
      projectCode: 881,
      versionCode: 67585,
      protocolVersion: 20,
      bound: true,
    });
    expect(readNoteProAdvertisement(data(0))?.bound).toBe(false);
    expect(readNoteProAdvertisement(data(9))?.bound).toBeNull();
  });

  it("writes the documented layout", () => {
    const device = {
      serial: "8810000000000001",
      projectCode: 883,
      versionCode: 67585,
      protocolVersion: 20,
      bound: false,
    };
    expect(hexBytes(encodeNoteProAdvertisement(device))).toBe(
      "5d00" +
        "02" +
        "7303" +
        "04" +
        "56" +
        "010801" +
        "08" +
        "8810000000000001" +
        "44140004" +
        "0100",
    );
    expect(() => encodeNoteProAdvertisement({ ...device, serial: "88" })).toThrow(RangeError);
  });

  it("ignores other devices", () => {
    expect(readNoteProAdvertisement(concatBytes(u16(0x4c), data(1).slice(2)))).toBeNull();
    expect(readNoteProAdvertisement(data(1).slice(0, -1))).toBeNull();
    expect(readNoteProAdvertisement(u32(0))).toBeNull();
  });
});

it("rejects truncated file headers, payloads and completion markers", () => {
  for (const bytes of [
    [2, 7, 0, 0, 0, 0, 0, 0, 0, 2, 42, 43],
    [2, 0, 0, 0, 0, 255, 255, 255, 255, 1, 1],
    [1, 29, 0, 7, 0, 0, 0],
  ]) {
    const packet = Uint8Array.from(bytes);
    expect(parseFilePacket(packet)).not.toBeNull();
    for (let end = 0; end < packet.length; end++)
      expect(parseFilePacket(packet.slice(0, end))).toBeNull();
  }
});
