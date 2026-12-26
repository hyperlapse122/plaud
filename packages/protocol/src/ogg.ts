import { asciiBytes, concatBytes, u16, u32, u8 } from "./bytes.js";

const CRC_TABLE = Uint32Array.from({ length: 256 }, (_, index) => {
  let value = index << 24;
  for (let bit = 0; bit < 8; bit++)
    value = value & 0x80000000 ? (value << 1) ^ 0x04c11db7 : value << 1;
  return value >>> 0;
});

const CRC_OFFSET = 22;
const PAGE_HEADER_SIZE = 27;
const LAST_PAGE = 4;
/** Granule positions of Opus count samples at this rate, whatever the input rate was. */
const OPUS_CLOCK = 48000;

function pageCrc(page: Uint8Array): number {
  let crc = 0;
  for (let index = 0; index < page.length; index++) {
    // The CRC field counts as zero.
    const byte = index >= CRC_OFFSET && index < CRC_OFFSET + 4 ? 0 : (page[index] ?? 0);
    crc = ((crc << 8) ^ (CRC_TABLE[(crc >>> 24) ^ byte] ?? 0)) >>> 0;
  }
  return crc;
}

interface OggPage {
  readonly stream: number;
  readonly granule: number;
  readonly bytes: Uint8Array;
}

/** Splits an Ogg file into pages. Throws at the first byte that is not a complete page. */
function* readPages(file: Uint8Array): Generator<OggPage> {
  const view = new DataView(file.buffer, file.byteOffset, file.byteLength);
  let offset = 0;
  while (offset < file.length) {
    const fail = (problem: string): never => {
      throw new Error(`the audio is damaged: ${problem} at byte ${offset}`);
    };
    if (offset + PAGE_HEADER_SIZE > file.length || view.getUint32(offset) !== 0x4f676753)
      fail("no Ogg page");
    const tableEnd = offset + PAGE_HEADER_SIZE + view.getUint8(offset + 26);
    if (tableEnd > file.length) fail("incomplete page");
    const end = file
      .subarray(offset + PAGE_HEADER_SIZE, tableEnd)
      .reduce((sum, length) => sum + length, tableEnd);
    if (end > file.length) fail("incomplete page");
    yield {
      stream: view.getUint32(offset + 14, true),
      granule: view.getUint32(offset + 6, true) + view.getUint32(offset + 10, true) * 2 ** 32,
      bytes: file.subarray(offset, end),
    };
    offset = end;
  }
}

/**
 * Throws unless the file is a run of complete Ogg pages with correct checksums. Page numbers prove nothing: a Note Pro
 * skips one after a pause.
 */
export function checkOgg(file: Uint8Array): void {
  let offset = 0;
  for (const { bytes } of readPages(file)) {
    const stored = new DataView(bytes.buffer, bytes.byteOffset).getUint32(CRC_OFFSET, true);
    if (stored !== pageCrc(bytes))
      throw new Error(`the audio is damaged: wrong checksum at byte ${offset}`);
    offset += bytes.length;
  }
  if (file.length === 0) throw new Error("the audio is empty");
}

/** Length of an Opus recording. A Note Pro file has a second stream without audio, so only the first one counts. */
export function oggDurationSeconds(file: Uint8Array): number {
  let audioStream: number | null = null;
  let last = 0;
  for (const { stream, granule } of readPages(file)) {
    audioStream ??= stream;
    if (stream === audioStream) last = Math.max(last, granule);
  }
  return last / OPUS_CLOCK;
}

/** Writes Opus packets of 20 ms each as an Ogg file with one stream. */
export function encodeOggOpus(packets: readonly Uint8Array[], inputSampleRate = 16000): Uint8Array {
  const stream = 1001;
  const packetsPerPage = 50;
  const samplesPerPacket = OPUS_CLOCK / 50;
  let sequence = 0;
  const page = (content: readonly Uint8Array[], flags: number, granule: number): Uint8Array => {
    const lengths = content.flatMap((packet) => [
      ...Array.from({ length: Math.floor(packet.length / 255) }, () => 255),
      packet.length % 255,
    ]);
    const bytes = concatBytes(
      asciiBytes("OggS"),
      u8(0),
      u8(flags),
      u32(granule >>> 0),
      u32(Math.floor(granule / 2 ** 32)),
      u32(stream),
      u32(sequence++),
      u32(0),
      u8(lengths.length),
      Uint8Array.from(lengths),
      ...content,
    );
    bytes.set(u32(pageCrc(bytes)), CRC_OFFSET);
    return bytes;
  };
  const vendor = asciiBytes("plaud-sdk");
  const pages = [
    page(
      [
        concatBytes(
          asciiBytes("OpusHead"),
          u8(1),
          u8(1),
          u16(0),
          u32(inputSampleRate),
          u16(0),
          u8(0),
        ),
      ],
      2,
      0,
    ),
    page([concatBytes(asciiBytes("OpusTags"), u32(vendor.length), vendor, u32(0))], 0, 0),
  ];
  for (let index = 0; index < packets.length; index += packetsPerPage) {
    const end = Math.min(index + packetsPerPage, packets.length);
    pages.push(
      page(
        packets.slice(index, end),
        end === packets.length ? LAST_PAGE : 0,
        end * samplesPerPacket,
      ),
    );
  }
  return concatBytes(...pages);
}

/** Android players need a single Opus stream. Preserve the original file separately. */
export function playbackOgg(file: Uint8Array): Uint8Array {
  checkOgg(file);
  let first: number | undefined;
  let length = 0;
  for (const page of readPages(file)) {
    first ??= page.stream;
    if (page.stream === first) length += page.bytes.length;
  }
  if (length === file.length) return file;
  const output = new Uint8Array(length);
  let position = 0;
  for (const page of readPages(file)) {
    if (page.stream !== first) continue;
    output.set(page.bytes, position);
    position += page.bytes.length;
  }
  return output;
}
