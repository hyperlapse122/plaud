import { hexBytes, readU16, readU24, readU8 } from "./bytes.js";

export const PROTOCOL_VERSION = 20;

const COMPANY_ID = 0x5d;
const DATA_SIZE = 23;
const NOTE_PRO_CODES: readonly number[] = [881, 883];

export interface NoteProAdvertisement {
  /** Identifies the device to the Plaud server. Do not log it. */
  readonly serial: string;
  readonly projectCode: number;
  readonly versionCode: number;
  readonly protocolVersion: number;
  /** Null when the advertisement does not say it. */
  readonly bound: boolean | null;
}

/** Reads manufacturer data that starts with the company id, as Bluetooth libraries for phones return it. */
export function readNoteProAdvertisement(
  manufacturerData: Uint8Array,
): NoteProAdvertisement | null {
  const data = manufacturerData.slice(2);
  if (readU16(manufacturerData, 0) !== COMPANY_ID || data.length !== DATA_SIZE) return null;
  // Length fields of the parts: project code, version letter and number, serial.
  if (data[0] !== 2 || data[3] !== 4 || data[4] !== 0x56 || data[8] !== 8) return null;
  const projectCode = readU16(data, 1);
  if (!NOTE_PRO_CODES.includes(projectCode)) return null;
  const bound = readU8(data, 22);
  return {
    serial: hexBytes(data.slice(9, 17)).toUpperCase(),
    projectCode,
    versionCode: readU24(data, 5),
    protocolVersion: readU16(data, 18),
    bound: data[21] === 1 && bound <= 1 ? bound === 1 : null,
  };
}
