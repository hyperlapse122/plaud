import { constants, createCipheriv, generateKeyPairSync, publicEncrypt } from "node:crypto";
import { describe, expect, it } from "vite-plus/test";
import {
  asciiBytes,
  crc16,
  applyAudioCipher,
  decryptAudio,
  isEncryptedAudio,
  parseAudioHeader,
  u16,
  u32,
} from "../src/index.js";

const KEY = Uint8Array.from({ length: 32 }, (_, i) => i);
const NONCE = Uint8Array.from({ length: 12 }, (_, i) => 0xa0 + i);

function encrypt(plain: Uint8Array, counter: number): Uint8Array {
  const iv = Buffer.concat([u32(counter), NONCE]);
  return createCipheriv("chacha20", KEY, iv).update(plain);
}

function recording(
  body: Uint8Array,
  options: { counter?: number; segmentSize?: number } = {},
): Uint8Array {
  const file = new Uint8Array(512 + body.length);
  file.set(asciiBytes("PLAUD.AI"), 0);
  file.set(u16(1), 0x08);
  file.set(u16(512), 0x0a);
  file.set(asciiBytes("user-1"), 0x10);
  file.set(u16(1), 0x30);
  file.set(u16(2), 0x32);
  file.set(u16(3), 0x34);
  file.set(u32(61), 0x36);
  file.set(u32(options.counter ?? 0), 0x80);
  file.set(NONCE, 0x84);
  file.set(u32(options.segmentSize ?? 0), 0x90);
  file.fill(0x5a, 0x100, 0x200);
  file.set(u32(crc16(file.subarray(0x10, 0x200))), 0x0c);
  file.set(body, 512);
  return file;
}

const PLAIN = Uint8Array.from({ length: 500 }, (_, i) => (i * 7) & 0xff);

describe("encrypted recording container", () => {
  it("reads every header field and checks the header crc", () => {
    const header = parseAudioHeader(recording(PLAIN, { counter: 4, segmentSize: 128 }));
    expect(header).toMatchObject({
      version: 1,
      crcMatches: true,
      userId: "user-1",
      counter: 4,
      nonce: NONCE,
      segmentSize: 128,
    });
    expect(header.keyCipher).toEqual(new Uint8Array(256).fill(0x5a));
  });

  it("reports a damaged header", () => {
    const file = recording(PLAIN);
    file[0x36] = 99;
    expect(parseAudioHeader(file).crcMatches).toBe(false);
  });

  it("decrypts one continuous stream", () => {
    expect(applyAudioCipher(recording(encrypt(PLAIN, 3), { counter: 3 }), KEY)).toEqual(PLAIN);
  });

  it("restarts the stream at each segment", () => {
    const body = new Uint8Array(PLAIN.length);
    for (let i = 0; i < PLAIN.length; i += 128) body.set(encrypt(PLAIN.subarray(i, i + 128), 0), i);
    expect(applyAudioCipher(recording(body, { segmentSize: 128 }), KEY)).toEqual(PLAIN);
  });

  it("opens the audio key with the private key of the account", () => {
    const { publicKey, privateKey } = generateKeyPairSync("rsa", { modulusLength: 2048 });
    const pem = privateKey.export({ type: "pkcs8", format: "pem" }).toString();
    const file = recording(encrypt(PLAIN, 0));
    const wrap = (key: Uint8Array) =>
      publicEncrypt({ key: publicKey, padding: constants.RSA_PKCS1_PADDING }, key);
    file.set(wrap(KEY), 0x100);
    expect(decryptAudio(file, pem)).toEqual(PLAIN);
    file.set(wrap(KEY.subarray(16)), 0x100);
    expect(() => decryptAudio(file, pem)).toThrow(/does not open/);
  });

  it("rejects files that are not encrypted recordings", () => {
    expect(isEncryptedAudio(asciiBytes("OggS"))).toBe(false);
    expect(() => parseAudioHeader(new Uint8Array(600))).toThrow(/not an encrypted recording/);
  });
});
