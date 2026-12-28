import { AUDIO_HEADER_SIZE, AUDIO_MAGIC, applyAudioCipher } from "../audio.js";
import { base64ToBytes } from "../base64.js";
import { asciiBytes, concatBytes, u16, u32 } from "../bytes.js";
import { crc16 } from "../crc.js";
import { encodeOggOpus } from "../ogg.js";
import { rsaEncryptForSimulator } from "../rsa.js";
import { SAMPLE_PACKETS_BASE64, SAMPLE_PACKET_SIZE } from "./sampleAudio.js";

const PACKETS_PER_SECOND = 50;
const PACKETS_PER_PAGE = 50;
const PAGE_HEADER_SIZE = 27;
/** `encodeOggOpus` gives each packet of the sample one entry in the table of its page. */
const pageSize = (packets: number): number => PAGE_HEADER_SIZE + packets * (1 + SAMPLE_PACKET_SIZE);

/** Stands in for the random numbers of the device. The simulator protects nothing. */
export function pseudoRandom(length: number, seed: number): Uint8Array {
  let state = (seed * 2654435761) >>> 0 || 1;
  return Uint8Array.from({ length }, () => {
    state ^= state << 13;
    state ^= state >>> 17;
    state = (state ^ (state << 5)) >>> 0;
    return state & 0xff;
  });
}

const packetCount = (seconds: number): number =>
  Math.max(1, Math.round(seconds * PACKETS_PER_SECOND));

/** The size of the audio alone, which replies about an active recording have. */
export const audioSize = (seconds: number): number =>
  Math.round(seconds * PACKETS_PER_SECOND) * SAMPLE_PACKET_SIZE;

function sampleAudio(packets: number): Uint8Array {
  const sample = base64ToBytes(SAMPLE_PACKETS_BASE64);
  const count = sample.length / SAMPLE_PACKET_SIZE;
  return encodeOggOpus(
    Array.from({ length: packets }, (_, index) => {
      const start = (index % count) * SAMPLE_PACKET_SIZE;
      return sample.subarray(start, start + SAMPLE_PACKET_SIZE);
    }),
  );
}

export interface RecordingOwner {
  readonly accountId: string;
  readonly publicKeyPem: string;
}

/** Wraps audio as a Note Pro does: a 512-byte header with the RSA-wrapped key, then ChaCha20 over the rest. */
function encryptRecording(
  sessionId: number,
  packets: number,
  { accountId, publicKeyPem }: RecordingOwner,
): Uint8Array {
  const audio = sampleAudio(packets);
  const key = pseudoRandom(32, sessionId);
  const file = new Uint8Array(AUDIO_HEADER_SIZE + audio.length);
  file.set(asciiBytes(AUDIO_MAGIC));
  file.set(concatBytes(u16(1), u16(AUDIO_HEADER_SIZE)), 0x08);
  file.set(asciiBytes(accountId.slice(0, 32)), 0x10);
  file.set(concatBytes(u16(1), u16(1), u16(1)), 0x30);
  file.set(pseudoRandom(12, sessionId + 1), 0x84);
  file.set(rsaEncryptForSimulator(key, publicKeyPem), 0x100);
  file.set(u32(crc16(file.subarray(0x10, AUDIO_HEADER_SIZE))), 0x0c);
  file.set(audio, AUDIO_HEADER_SIZE);
  // The stream cipher is its own inverse.
  file.set(applyAudioCipher(file, key), AUDIO_HEADER_SIZE);
  return file;
}

export const recordingFile = (
  sessionId: number,
  seconds: number,
  owner: RecordingOwner,
): Uint8Array => encryptRecording(sessionId, packetCount(seconds), owner);

/** The file of a recording that still runs. The finished file starts with every byte that this one has given. */
export class GrowingFile {
  /** Encrypted ahead of the clock, so that a long recording is not encrypted again for each second. */
  private ahead: Uint8Array = new Uint8Array();
  private pagesAhead = 0;

  constructor(
    private readonly sessionId: number,
    private readonly owner: RecordingOwner,
  ) {}

  /** The bytes that no later audio changes. The last page stays back, because the end of the file marks it. */
  read(seconds: number): Uint8Array {
    const pages = Math.floor((packetCount(seconds) - 1) / PACKETS_PER_PAGE);
    if (this.pagesAhead <= pages) {
      this.pagesAhead = Math.max(16, pages * 2);
      this.ahead = encryptRecording(
        this.sessionId,
        this.pagesAhead * PACKETS_PER_PAGE + 1,
        this.owner,
      );
    }
    const missing = (this.pagesAhead - pages) * pageSize(PACKETS_PER_PAGE) + pageSize(1);
    return this.ahead.subarray(0, this.ahead.length - missing);
  }

  finish(seconds: number): Uint8Array {
    return recordingFile(this.sessionId, seconds, this.owner);
  }
}
