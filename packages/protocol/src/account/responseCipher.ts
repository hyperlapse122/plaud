import { cbc } from "@noble/ciphers/aes.js";
import { hmac } from "@noble/hashes/hmac.js";
import { sha256 } from "@noble/hashes/sha2.js";
import { base64ToBytes } from "../base64.js";
import { utf8Decode } from "../bytes.js";

const KEY_SIZE = 32;
const VERSION = 0x80;
/** Version u8, time u64, initial vector. */
const BODY_OFFSET = 25;
const MAC_SIZE = 32;

/** Opens a Fernet token: AES-128-CBC with HMAC-SHA256. The key is base64url, its first half signs and the rest encrypts. */
export function openFernetToken(token: string, keyBase64: string): string {
  const key = base64ToBytes(keyBase64);
  if (key.length !== KEY_SIZE) throw new RangeError(`the response key must have ${KEY_SIZE} bytes`);
  const raw = base64ToBytes(token);
  const macOffset = raw.length - MAC_SIZE;
  if (macOffset <= BODY_OFFSET || raw[0] !== VERSION) throw new RangeError("not a Fernet token");
  const expected = hmac(sha256, key.subarray(0, 16), raw.subarray(0, macOffset));
  if (!expected.every((byte, index) => byte === raw[macOffset + index])) {
    throw new Error("the response key does not open this reply");
  }
  return utf8Decode(
    cbc(key.subarray(16), raw.subarray(9, BODY_OFFSET)).decrypt(
      raw.subarray(BODY_OFFSET, macOffset),
    ),
  );
}
