export const GattUuids = {
  service: "00001910-0000-1000-8000-00805f9b34fb",
  notify: "00002bb0-0000-1000-8000-00805f9b34fb",
  write: "00002bb1-0000-1000-8000-00805f9b34fb",
} as const;

/** One Bluetooth connection. An adapter for each platform implements it. */
export interface BleConnection {
  /** Finds services and characteristics. Runs before the first read, write or subscription. */
  discover(): Promise<void>;
  /** Absent where the system chooses the size by itself. */
  requestMtu?(mtu: number): Promise<number>;
  writeCharacteristic(
    serviceUuid: string,
    characteristicUuid: string,
    data: Uint8Array,
  ): Promise<void>;
  /** `onError` also reports a lost connection. */
  subscribe(
    serviceUuid: string,
    characteristicUuid: string,
    onValue: (data: Uint8Array) => void,
    onError?: (error: Error) => void,
  ): Promise<() => Promise<void>>;
  disconnect(): Promise<void>;
}

export interface BleCentral {
  connect(deviceId: string): Promise<BleConnection>;
}
