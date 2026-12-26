export function concatBytes(...parts: readonly Uint8Array[]): Uint8Array {
  const out = new Uint8Array(parts.reduce((sum, part) => sum + part.length, 0));
  let offset = 0;
  for (const part of parts) {
    out.set(part, offset);
    offset += part.length;
  }
  return out;
}

/** Little-endian, like every integer of the protocol. */
function unsigned(value: number, size: number): Uint8Array {
  const out = new Uint8Array(size);
  let rest = value < 0 ? value + 2 ** (8 * size) : value;
  for (let index = 0; index < size; index++) {
    out[index] = rest % 0x100;
    rest = Math.floor(rest / 0x100);
  }
  return out;
}

export const u8 = (value: number): Uint8Array => unsigned(value, 1);
export const u16 = (value: number): Uint8Array => unsigned(value, 2);
export const u24 = (value: number): Uint8Array => unsigned(value, 3);
export const u32 = (value: number): Uint8Array => unsigned(value, 4);
/** Exact up to 2^53. */
export const u64 = (value: number): Uint8Array => unsigned(value, 8);

/** Returns 0 for a field that the frame does not have. */
function readUnsigned(bytes: Uint8Array, offset: number, size: number): number {
  if (offset < 0 || offset + size > bytes.length) return 0;
  let value = 0;
  for (let index = size - 1; index >= 0; index--)
    value = value * 0x100 + (bytes[offset + index] ?? 0);
  return value;
}

export const readU8 = (bytes: Uint8Array, offset: number): number => readUnsigned(bytes, offset, 1);
export const readU16 = (bytes: Uint8Array, offset: number): number =>
  readUnsigned(bytes, offset, 2);
export const readU24 = (bytes: Uint8Array, offset: number): number =>
  readUnsigned(bytes, offset, 3);
export const readU32 = (bytes: Uint8Array, offset: number): number =>
  readUnsigned(bytes, offset, 4);
export const readU64 = (bytes: Uint8Array, offset: number): number =>
  readUnsigned(bytes, offset, 8);

export function hexBytes(bytes: Uint8Array): string {
  let out = "";
  for (const byte of bytes) out += byte.toString(16).padStart(2, "0");
  return out;
}

/** Characters outside ASCII become question marks. */
export function asciiBytes(text: string): Uint8Array {
  return Uint8Array.from(text, (character) =>
    character < "\u0080" ? character.charCodeAt(0) : 0x3f,
  );
}

export function asciiString(bytes: Uint8Array, start = 0, end = bytes.length): string {
  let out = "";
  for (let index = start; index < end; index++)
    out += String.fromCharCode((bytes[index] ?? 0) & 0x7f);
  return out;
}

/** UTF-8 without `TextEncoder`, which not every JavaScript engine for apps has. */
export function utf8Encode(text: string): Uint8Array {
  const out: number[] = [];
  for (const character of text) {
    const code = character.codePointAt(0) ?? 0;
    if (code < 0x80) out.push(code);
    else if (code < 0x800) out.push(0xc0 | (code >> 6), 0x80 | (code & 0x3f));
    else if (code < 0x10000)
      out.push(0xe0 | (code >> 12), 0x80 | ((code >> 6) & 0x3f), 0x80 | (code & 0x3f));
    else
      out.push(
        0xf0 | (code >> 18),
        0x80 | ((code >> 12) & 0x3f),
        0x80 | ((code >> 6) & 0x3f),
        0x80 | (code & 0x3f),
      );
  }
  return Uint8Array.from(out);
}

/** Drops a character that is cut off at the end. */
export function utf8Decode(bytes: Uint8Array, start = 0, end = bytes.length): string {
  let out = "";
  let index = start;
  while (index < end) {
    const lead = bytes[index++] ?? 0;
    const more = lead >= 0xf0 ? 3 : lead >= 0xe0 ? 2 : lead >= 0xc0 ? 1 : 0;
    if (index + more > end) break;
    let code = more === 0 ? lead : lead & (0x3f >> more);
    for (let count = 0; count < more; count++) code = (code << 6) | ((bytes[index++] ?? 0) & 0x3f);
    out += code > 0x10ffff ? "\ufffd" : String.fromCodePoint(code);
  }
  return out;
}

/** Text up to the first zero byte. */
export function zeroEndedText(bytes: Uint8Array, start: number, end = bytes.length): string {
  const zero = bytes.indexOf(0, start);
  return utf8Decode(bytes, start, zero < 0 || zero > end ? end : zero);
}
