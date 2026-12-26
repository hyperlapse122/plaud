import { base64ToBytes } from "./base64.js";

/** RSA private key as CRT numbers. JavaScript only, because React Native has no `node:crypto`. */
interface RsaPrivateKey {
  readonly size: number;
  readonly p: bigint;
  readonly q: bigint;
  readonly dp: bigint;
  readonly dq: bigint;
  readonly qInverse: bigint;
}

function toBigInt(bytes: Uint8Array): bigint {
  let hex = "";
  for (const byte of bytes) hex += byte.toString(16).padStart(2, "0");
  return hex === "" ? 0n : BigInt(`0x${hex}`);
}

function toBytes(value: bigint, length: number): Uint8Array {
  const hex = value.toString(16).padStart(length * 2, "0");
  return Uint8Array.from({ length }, (_, index) =>
    Number.parseInt(hex.slice(index * 2, index * 2 + 2), 16),
  );
}

function modPow(base: bigint, exponent: bigint, modulus: bigint): bigint {
  let result = 1n;
  let square = base % modulus;
  for (let rest = exponent; rest > 0n; rest >>= 1n) {
    if (rest & 1n) result = (result * square) % modulus;
    square = (square * square) % modulus;
  }
  return result;
}

/** Splits a DER sequence into the contents of its elements. */
function readElements(der: Uint8Array): { readonly tag: number; readonly content: Uint8Array }[] {
  const elements = [];
  for (let offset = 0; offset < der.length;) {
    const tag = der[offset]!;
    let length = der[offset + 1]!;
    offset += 2;
    if (length > 0x80) {
      const count = length & 0x7f;
      length = Number(toBigInt(der.subarray(offset, offset + count)));
      offset += count;
    }
    if (offset + length > der.length) throw new RangeError("the private key is cut off");
    elements.push({ tag, content: der.subarray(offset, offset + length) });
    offset += length;
  }
  return elements;
}

const SEQUENCE = 0x30;
const OCTET_STRING = 0x04;

/** Reads a PKCS#8 (`PRIVATE KEY`) or PKCS#1 (`RSA PRIVATE KEY`) PEM. */
function parsePrivateKey(pem: string): RsaPrivateKey {
  const body = /-----BEGIN (?:RSA )?PRIVATE KEY-----([\s\S]+?)-----END/.exec(pem)?.[1];
  if (body === undefined) throw new Error("not an RSA private key PEM");
  let fields = readElements(readElements(base64ToBytes(body))[0]?.content ?? new Uint8Array());
  if (fields[1]?.tag === SEQUENCE && fields[2]?.tag === OCTET_STRING) {
    fields = readElements(readElements(fields[2].content)[0]?.content ?? new Uint8Array());
  }
  const numbers = fields.map((field) => toBigInt(field.content));
  const [, modulus, , , p, q, dp, dq, qInverse] = numbers;
  if (
    modulus === undefined ||
    p === undefined ||
    q === undefined ||
    dp === undefined ||
    dq === undefined ||
    qInverse === undefined
  ) {
    throw new Error("not an RSA private key PEM");
  }
  if (p * q !== modulus) throw new Error("the RSA private key is damaged");
  return { size: Math.ceil(modulus.toString(16).length / 2), p, q, dp, dq, qInverse };
}

let lastKey: { readonly pem: string; readonly key: RsaPrivateKey } | null = null;

/** Decrypts a PKCS#1 v1.5 block. Throws when the padding is wrong, which is what a wrong key gives. */
export function rsaDecrypt(block: Uint8Array, privateKeyPem: string): Uint8Array {
  if (lastKey?.pem !== privateKeyPem)
    lastKey = { pem: privateKeyPem, key: parsePrivateKey(privateKeyPem) };
  const { size, p, q, dp, dq, qInverse } = lastKey.key;
  if (block.length !== size)
    throw new RangeError(`the RSA block must have ${size} bytes, got ${block.length}`);
  const cipher = toBigInt(block);
  const m1 = modPow(cipher, dp, p);
  const m2 = modPow(cipher, dq, q);
  const h = ((((m1 - m2) * qInverse) % p) + p) % p;
  const message = toBytes(m2 + h * q, size);
  const end = message.indexOf(0, 2);
  if (message[0] !== 0 || message[1] !== 2 || end < 10)
    throw new Error("the RSA key does not open this block");
  return message.slice(end + 1);
}

/** Encrypts like a device does, for simulators and tests. The padding is not random, so it protects nothing. */
export function rsaEncryptForSimulator(message: Uint8Array, publicKeyPem: string): Uint8Array {
  const body = /-----BEGIN PUBLIC KEY-----([\s\S]+?)-----END/.exec(publicKeyPem)?.[1];
  if (body === undefined) throw new Error("not an RSA public key PEM");
  const [, bitString] = readElements(
    readElements(base64ToBytes(body))[0]?.content ?? new Uint8Array(),
  );
  // The first byte of a bit string counts its unused bits.
  const [modulus, exponent] = readElements(
    readElements(bitString?.content.subarray(1) ?? new Uint8Array())[0]?.content ??
      new Uint8Array(),
  );
  if (!modulus || !exponent) throw new Error("not an RSA public key PEM");
  const n = toBigInt(modulus.content);
  const size = Math.ceil(n.toString(16).length / 2);
  const block = new Uint8Array(size).fill(0xff);
  if (message.length > size - 11) throw new RangeError(`the message exceeds ${size - 11} bytes`);
  block.set([0, 2]);
  block[size - message.length - 1] = 0;
  block.set(message, size - message.length);
  return toBytes(modPow(toBigInt(block), toBigInt(exponent.content), n), size);
}
