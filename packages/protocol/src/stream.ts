import { chacha20 } from "@noble/ciphers/chacha.js";
import { AUDIO_HEADER_SIZE, isEncryptedAudio, parseAudioHeader } from "./audio.js";
import { concatBytes, readU32, asciiString } from "./bytes.js";
import { checkOgg, encodeOggOpus } from "./ogg.js";
import { rsaDecrypt } from "./rsa.js";
import type { RecordingChunk } from "./library/source.js";

function openAudio(header: Uint8Array, privateKeyPem: string) {
  const { keyCipher, nonce, segmentSize, counter } = parseAudioHeader(header);
  const key = rsaDecrypt(keyCipher, privateKeyPem);
  if (key.length !== 32) throw new Error("The private key does not open this recording");
  let position = 0;
  return (bytes: Uint8Array) => {
    const out = new Uint8Array(bytes.length);
    for (let i = 0; i < bytes.length;) {
      const length = segmentSize
        ? Math.min(bytes.length - i, segmentSize - position)
        : bytes.length - i;
      const skip = position % 64;
      const input = new Uint8Array(skip + length);
      input.set(bytes.subarray(i, i + length), skip);
      const plain = chacha20(key, nonce, input, undefined, counter + Math.floor(position / 64));
      out.set(plain.subarray(skip), i);
      i += length;
      position += length;
      if (position === segmentSize) position = 0;
    }
    return out;
  };
}

/** Emits independently playable Ogg batches from contiguous Note Pro file chunks. */
export async function* liveOgg(
  chunks: AsyncIterable<RecordingChunk>,
  privateKeyPem: string,
): AsyncGenerator<Uint8Array> {
  let offset = 0;
  let decrypt: ((bytes: Uint8Array) => Uint8Array) | undefined;
  let pending: Uint8Array = new Uint8Array();
  let serial: number | undefined;
  let packet: number[] = [];
  let headers = 0;
  for await (const chunk of chunks) {
    if (chunk.offset !== offset || !chunk.data.length)
      throw new Error("Noncontiguous recording data");
    offset += chunk.data.length;
    if (!decrypt) {
      pending = concatBytes(pending, chunk.data);
      if (pending.length < 8) continue;
      if (asciiString(pending, 0, 4) === "OggS") decrypt = (bytes) => bytes;
      else {
        if (pending.length < AUDIO_HEADER_SIZE) continue;
        if (!isEncryptedAudio(pending)) throw new Error("Unsupported audio header");
        decrypt = openAudio(pending, privateKeyPem);
        pending = decrypt(pending.subarray(AUDIO_HEADER_SIZE));
      }
    } else pending = concatBytes(pending, decrypt(chunk.data));
    while (pending.length >= 27) {
      if (asciiString(pending, 0, 4) !== "OggS") throw new Error("Missing Ogg page");
      let start = 27 + pending[26]!;
      if (start > pending.length) break;
      const sizes = pending.subarray(27, start);
      const end = start + sizes.reduce((a, b) => a + b, 0);
      if (end > pending.length) break;
      const page = pending.subarray(0, end);
      pending = pending.subarray(end);
      checkOgg(page);
      const id = readU32(page, 14);
      serial ??= id;
      if (serial !== id) continue;
      const frames: Uint8Array[] = [];
      for (const size of sizes) {
        packet.push(...page.subarray(start, start + size));
        if (packet.length > 65536) throw new Error("Oversized Opus packet");
        start += size;
        if (size === 255) continue;
        const data = Uint8Array.from(packet);
        packet = [];
        if (headers < 2) {
          if (asciiString(data, 0, 8) !== (headers === 0 ? "OpusHead" : "OpusTags"))
            throw new Error("Invalid Opus header");
          headers++;
        } else frames.push(data);
      }
      if (frames.length) yield encodeOggOpus(frames);
    }
  }
}
