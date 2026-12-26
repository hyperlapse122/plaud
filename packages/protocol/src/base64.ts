const ALPHABET = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const VALUES = new Map(Array.from(ALPHABET, (character, index) => [character, index]));
VALUES.set("-", 62);
VALUES.set("_", 63);

/** Base64 without `Buffer`, which React Native does not have. */
export function bytesToBase64(bytes: Uint8Array): string {
  let out = "";
  for (let i = 0; i < bytes.length; i += 3) {
    const b0 = bytes[i]!;
    const b1 = bytes[i + 1];
    const b2 = bytes[i + 2];
    out += ALPHABET[b0 >> 2];
    out += ALPHABET[((b0 & 0x03) << 4) | ((b1 ?? 0) >> 4)];
    out += b1 === undefined ? "=" : ALPHABET[((b1 & 0x0f) << 2) | ((b2 ?? 0) >> 6)];
    out += b2 === undefined ? "=" : ALPHABET[b2 & 0x3f];
  }
  return out;
}

/** Reads base64 and base64url, with or without padding and line breaks. */
export function base64ToBytes(text: string): Uint8Array {
  const clean = text.replace(/\s+/gu, "").replace(/={1,2}$/u, "");
  if (clean.length % 4 === 1) throw new RangeError("invalid base64 length");
  const out = new Uint8Array(Math.floor((clean.length * 3) / 4));
  let bits = 0;
  let count = 0;
  let position = 0;
  for (const character of clean) {
    const value = VALUES.get(character);
    if (value === undefined) throw new RangeError("invalid base64 character");
    bits = ((bits << 6) | value) & 0xffffff;
    count += 6;
    if (count >= 8) {
      count -= 8;
      out[position++] = (bits >> count) & 0xff;
    }
  }
  return out;
}
