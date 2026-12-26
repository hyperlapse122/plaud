import type { NoteProAdvertisement } from "./advertisement.js";
import type { BleConnection } from "./gatt.js";

export interface NearbyDevice extends Pick<
  NoteProAdvertisement,
  "serial" | "versionCode" | "bound"
> {
  /** Identifies the device on this phone only. */
  readonly id: string;
  connect(): Promise<BleConnection>;
}

export type RadioProblem = "bluetoothOff" | "bluetoothDenied" | "bluetoothMissing";

export interface Radio {
  /** Reports Note Pro devices with a supported protocol until the returned function is called. */
  scan(
    onDevice: (device: NearbyDevice) => void,
    onProblem: (problem: RadioProblem) => void,
  ): () => void;
}
