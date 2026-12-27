import { GattUuids, type BleConnection } from "@hyperlapse122/plaud-protocol";

// Web Bluetooth is optional and absent from TypeScript's standard DOM declarations.
interface Characteristic extends EventTarget {
  readonly value?: DataView | null;
  readonly properties: { readonly write: boolean; readonly writeWithoutResponse: boolean };
  startNotifications(): Promise<unknown>;
  stopNotifications(): Promise<unknown>;
  writeValueWithResponse(bytes: Uint8Array<ArrayBuffer>): Promise<void>;
  writeValueWithoutResponse(bytes: Uint8Array<ArrayBuffer>): Promise<void>;
}
interface Device extends EventTarget {
  readonly gatt?: {
    readonly connected: boolean;
    connect(): Promise<unknown>;
    disconnect(): void;
    getPrimaryService(
      uuid: string,
    ): Promise<{ getCharacteristic(uuid: string): Promise<Characteristic> }>;
  };
}
interface Bluetooth {
  requestDevice(options: { acceptAllDevices: true; optionalServices: string[] }): Promise<Device>;
}
function bluetooth(): Bluetooth | undefined {
  return (globalThis.navigator as (Navigator & { bluetooth?: Bluetooth }) | undefined)?.bluetooth;
}

/** Checks API availability. The chooser still needs a user gesture and permission. */
export function supportsWebBluetooth(): boolean {
  return typeof bluetooth()?.requestDevice === "function";
}

/** Opens the browser chooser. Some recorders omit the service UUID from advertisements. */
export async function requestNotePro(): Promise<BleConnection> {
  const api = bluetooth();
  if (!api) throw new Error("Web Bluetooth requires a supported browser and a secure context");
  const device = await api.requestDevice({
    acceptAllDevices: true,
    optionalServices: [GattUuids.service],
  });
  const gatt = device.gatt;
  if (!gatt) throw new Error("The selected device has no GATT server");
  let tx: Characteristic | undefined;
  let rx: Characteristic | undefined;
  let release: (() => void) | undefined;
  let closed = false;
  let tail = Promise.resolve();
  return {
    async discover() {
      if (closed) throw new Error("Connection closed");
      if (rx) return;
      try {
        await gatt.connect();
        const service = await gatt.getPrimaryService(GattUuids.service);
        tx = await service.getCharacteristic(GattUuids.write);
        rx = await service.getCharacteristic(GattUuids.notify);
        if (closed) throw new Error("Connection closed");
      } catch (error) {
        gatt.disconnect();
        throw error;
      }
    },
    writeCharacteristic(service, id, data) {
      const writer = tx;
      if (!writer || service !== GattUuids.service || id !== GattUuids.write)
        return Promise.reject(new Error("Unknown write characteristic"));
      const bytes = data.slice();
      // A push acknowledgement can overlap the next user command.
      const pending = tail.then(async () => {
        if (closed || !gatt.connected) throw new Error("Connection closed");
        if (writer.properties.write) await writer.writeValueWithResponse(bytes);
        else if (writer.properties.writeWithoutResponse)
          await writer.writeValueWithoutResponse(bytes);
        else throw new Error("The characteristic is not writable");
      });
      tail = pending.catch(() => undefined);
      return pending;
    },
    async subscribe(service, id, receive, fail) {
      const reader = rx;
      if (closed || !reader || service !== GattUuids.service || id !== GattUuids.notify)
        throw new Error("Unknown notification characteristic");
      if (release) throw new Error("Already subscribed");
      const read = () => {
        const v = reader.value;
        if (v) receive(new Uint8Array(v.buffer, v.byteOffset, v.byteLength).slice());
      };
      const lost = () => {
        closed = true;
        cleanup();
        fail?.(new Error("GATT disconnected"));
      };
      const cleanup = () => {
        reader.removeEventListener("characteristicvaluechanged", read);
        device.removeEventListener("gattserverdisconnected", lost);
        release = undefined;
      };
      release = cleanup;
      device.addEventListener("gattserverdisconnected", lost);
      reader.addEventListener("characteristicvaluechanged", read);
      try {
        await reader.startNotifications();
        if (closed) throw new Error("Connection closed");
      } catch (error) {
        cleanup();
        throw error;
      }
      return async () => {
        if (release !== cleanup) return;
        cleanup();
        if (gatt.connected) await reader.stopNotifications();
      };
    },
    async disconnect() {
      closed = true;
      release?.();
      if (gatt.connected) gatt.disconnect();
    },
  };
}
