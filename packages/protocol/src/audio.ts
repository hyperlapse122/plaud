import { chacha20 } from "@noble/ciphers/chacha.js";
import { asciiString, readU16, readU32 } from "./bytes.js";
import { crc16 } from "./crc.js";
import { rsaDecrypt } from "./rsa.js";

export const AUDIO_MAGIC = "PLAUD.AI";
export const AUDIO_HEADER_SIZE = 512;
const AUDIO_KEY_SIZE = 32;

/** The 512-byte header of an encrypted recording. */
export interface AudioHeader {
  readonly version: number;
  readonly crcMatches: boolean;
  readonly userId: string;
  /** Block counter at which the cipher starts. */
  readonly counter: number;
  readonly nonce: Uint8Array;
  /** 0 means one continuous stream. Otherwise each segment starts again at `counter`. */
  readonly segmentSize: number;
  /** The audio key, encrypted for the account. */
  readonly keyCipher: Uint8Array;
}

export function isEncryptedAudio(file: Uint8Array): boolean {
  return file.length >= AUDIO_HEADER_SIZE && asciiString(file, 0, 8) === AUDIO_MAGIC;
}

export function parseAudioHeader(file: Uint8Array): AudioHeader {
  if (!isEncryptedAudio(file)) throw new RangeError("not an encrypted recording");
  const headerSize = readU16(file, 0x0a);
  if (headerSize !== AUDIO_HEADER_SIZE)
    throw new RangeError(`unsupported header size ${headerSize}`);
  return {
    version: readU16(file, 0x08),
    crcMatches: readU32(file, 0x0c) === crc16(file.subarray(0x10, AUDIO_HEADER_SIZE)),
    userId: asciiString(file, 0x10, 0x30).replace(/\0.*$/su, ""),
    counter: readU32(file, 0x80),
    nonce: file.slice(0x84, 0x90),
    segmentSize: readU32(file, 0x90),
    keyCipher: file.slice(0x100, 0x200),
  };
}

/** Applies ChaCha20 to the part after the header. The cipher is its own inverse, and the file has no authentication tag. */
export function applyAudioCipher(file: Uint8Array, key: Uint8Array): Uint8Array {
  const { nonce, counter, segmentSize } = parseAudioHeader(file);
  const body = file.subarray(AUDIO_HEADER_SIZE);
  const step = segmentSize > 0 ? segmentSize : body.length;
  const out = new Uint8Array(body.length);
  for (let offset = 0; offset < body.length; offset += step) {
    out.set(chacha20(key, nonce, body.subarray(offset, offset + step), undefined, counter), offset);
  }
  return out;
}

/** Turns an encrypted recording into Ogg audio. Throws when the private key belongs to another account. */
export function decryptAudio(file: Uint8Array, privateKeyPem: string): Uint8Array {
  const key = rsaDecrypt(parseAudioHeader(file).keyCipher, privateKeyPem);
  if (key.length !== AUDIO_KEY_SIZE)
    throw new Error("the private key does not open this recording");
  return applyAudioCipher(file, key);
}
