import { chacha20poly1305 } from "@noble/ciphers/chacha.js";
import { base64ToBytes } from "./base64.js";
import {
  asciiBytes,
  asciiString,
  concatBytes,
  readU16,
  readU32,
  u16,
  u32,
  u8,
  utf8Encode,
} from "./bytes.js";
import { rsaDecrypt, rsaEncryptForSimulator } from "./rsa.js";

/** Frame types before the session is encrypted. */
export const KeyFrame = {
  /** The app sends the signature of the serial number. */
  SIGNATURE: 0xfe10,
  /** The device accepts the signature and waits for a public key. */
  SIGNATURE_ACCEPTED: 0xfe11,
  /** The app sends its public key, and the device answers with the session keys under the same type. */
  KEYS: 0xfe12,
} as const;

const CHUNK_SIZE = 100;
const MAX_PUBLIC_KEY_SIZE = 507;
const SESSION_MARKER = "PLAUD.AI";
const SESSION_KEYS_SIZE = 56;

export interface KeyPacket {
  readonly type: number;
  readonly total: number;
  readonly index: number;
  readonly data: Uint8Array;
}

/** Splits data into packets: type u16, number of packets u8, index u8, data. */
export function buildKeyPackets(type: number, data: Uint8Array): Uint8Array[] {
  const total = Math.ceil(data.length / CHUNK_SIZE);
  if (total < 1 || total > 255) throw new RangeError(`cannot send ${data.length} bytes`);
  return Array.from({ length: total }, (_, index) =>
    concatBytes(
      u16(type),
      u8(total),
      u8(index),
      data.subarray(index * CHUNK_SIZE, (index + 1) * CHUNK_SIZE),
    ),
  );
}

export function parseKeyPacket(packet: Uint8Array): KeyPacket {
  const [total = 0, index = 0] = packet.subarray(2);
  if (packet.length < 4 || index >= total) throw new RangeError("damaged key packet");
  return { type: readU16(packet, 0), total, index, data: packet.slice(4) };
}

/** Joins the packets of one message, in any order. */
export function joinKeyPackets(packets: readonly Uint8Array[]): Uint8Array {
  const parts = packets.map(parseKeyPacket).sort((a, b) => a.index - b.index);
  if (
    parts.length === 0 ||
    parts.some((part, index) => part.index !== index || part.total !== parts.length)
  ) {
    throw new RangeError("a key packet is missing");
  }
  return concatBytes(...parts.map((part) => part.data));
}

export const buildSignaturePackets = (signatureBase64: string): Uint8Array[] =>
  buildKeyPackets(KeyFrame.SIGNATURE, base64ToBytes(signatureBase64));

export function buildPublicKeyPackets(publicKeyPem: string): Uint8Array[] {
  const key = utf8Encode(publicKeyPem);
  if (key.length > MAX_PUBLIC_KEY_SIZE)
    throw new RangeError(`the public key exceeds ${MAX_PUBLIC_KEY_SIZE} bytes`);
  return buildKeyPackets(KeyFrame.KEYS, key);
}

export interface SessionKeys {
  readonly key: Uint8Array;
  readonly nonce: Uint8Array;
  readonly aad: Uint8Array;
}

const cipherOf = ({ key, nonce, aad }: SessionKeys) => chacha20poly1305(key, nonce, aad);

/** Reads the session keys that the device encrypted for the public key of the account. */
export function openSessionKeys(envelope: Uint8Array, privateKeyPem: string): SessionKeys {
  const plain = rsaDecrypt(envelope, privateKeyPem);
  const keys = {
    key: plain.slice(0, 32),
    nonce: plain.slice(32, 44),
    aad: plain.slice(44, SESSION_KEYS_SIZE),
  };
  if (keys.aad.length !== 12) throw new RangeError("the session keys are cut off");
  const marker = cipherOf(keys).decrypt(plain.subarray(SESSION_KEYS_SIZE));
  if (asciiString(marker) !== SESSION_MARKER) throw new Error("the session keys are wrong");
  return keys;
}

/** What a device sends for `openSessionKeys`. For simulators and tests. */
export function sealSessionKeysForSimulator(keys: SessionKeys, publicKeyPem: string): Uint8Array {
  const marker = cipherOf(keys).encrypt(asciiBytes(SESSION_MARKER));
  return rsaEncryptForSimulator(concatBytes(keys.key, keys.nonce, keys.aad, marker), publicKeyPem);
}

/**
 * Encrypts frames with ChaCha20-Poly1305. The keys and the nonce stay the same for the whole session, and a sequence
 * number in front of each frame makes a repeated packet useless.
 */
export class SessionCipher {
  /** The first frame has number 2. */
  private sent = 1;
  private received = -1;

  constructor(private readonly keys: SessionKeys) {}

  seal(frame: Uint8Array): Uint8Array {
    this.sent += 1;
    return cipherOf(this.keys).encrypt(concatBytes(u32(this.sent), frame));
  }

  /** Throws for a changed or repeated packet. */
  open(packet: Uint8Array): Uint8Array {
    const plain = cipherOf(this.keys).decrypt(packet);
    if (plain.length < 4) throw new RangeError("the packet has no sequence number");
    const sequence = readU32(plain, 0);
    if (sequence <= this.received)
      throw new Error(`packet ${sequence} is not newer than ${this.received}`);
    this.received = sequence;
    return plain.slice(4);
  }
}
