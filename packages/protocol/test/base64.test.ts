import { randomBytes } from "node:crypto";
import { describe, expect, it } from "vite-plus/test";
import { base64ToBytes, bytesToBase64 } from "../src/index.js";

describe("base64", () => {
  it("matches Node for every length and both alphabets", () => {
    for (let length = 0; length < 70; length++) {
      const bytes = randomBytes(length);
      expect(bytesToBase64(bytes)).toBe(bytes.toString("base64"));
      expect(Buffer.from(base64ToBytes(bytes.toString("base64")))).toEqual(bytes);
      expect(Buffer.from(base64ToBytes(bytes.toString("base64url")))).toEqual(bytes);
    }
    expect(Buffer.from(base64ToBytes("AAEC\n/w==\n"))).toEqual(Buffer.from([0, 1, 2, 255]));
  });

  it("rejects malformed text", () => {
    expect(() => base64ToBytes("abcde")).toThrow(/length/);
    expect(() => base64ToBytes("!!!!")).toThrow(/character/);
  });
});
