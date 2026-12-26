import {
  type BleCentral,
  type BleConnection,
  base64ToBytes,
  bytesToBase64,
} from "@hyperlapse122/plaud-protocol";
import type { BleManager, Device } from "react-native-ble-plx";

/** Android reports these statuses when a connection fails for a moment. */
const TRANSIENT_ANDROID_STATUSES: readonly unknown[] = [133, 147, 62];
const CONNECT_ATTEMPTS = 6;
const RETRY_DELAY_MS = 400;
const CONNECT_TIMEOUT_MS = 15_000;

function connectionOf(device: Device): BleConnection {
  return {
    async discover() {
      await device.discoverAllServicesAndCharacteristics();
    },
    async requestMtu(mtu) {
      return (await device.requestMTU(mtu)).mtu ?? mtu;
    },
    async writeCharacteristic(serviceUuid, characteristicUuid, data) {
      await device.writeCharacteristicWithResponseForService(
        serviceUuid,
        characteristicUuid,
        bytesToBase64(data),
      );
    },
    async subscribe(serviceUuid, characteristicUuid, onValue, onError) {
      const subscription = device.monitorCharacteristicForService(
        serviceUuid,
        characteristicUuid,
        (error, characteristic) => {
          if (error) onError?.(error);
          else if (characteristic?.value != null) onValue(base64ToBytes(characteristic.value));
        },
      );
      return async () => subscription.remove();
    },
    async disconnect() {
      await device.cancelConnection();
    },
  };
}

/** Connects through the `BleManager` of react-native-ble-plx. */
export class RnBleCentral implements BleCentral {
  constructor(private readonly manager: Pick<BleManager, "connectToDevice">) {}

  async connect(deviceId: string): Promise<BleConnection> {
    for (let attempt = 1; ; attempt++) {
      try {
        return connectionOf(
          await this.manager.connectToDevice(deviceId, { timeout: CONNECT_TIMEOUT_MS }),
        );
      } catch (error) {
        // The library reports a status below 128 as an ATT error.
        const { androidErrorCode, attErrorCode } = error as {
          androidErrorCode?: unknown;
          attErrorCode?: unknown;
        };
        const status = androidErrorCode ?? attErrorCode;
        if (attempt === CONNECT_ATTEMPTS || !TRANSIENT_ANDROID_STATUSES.includes(status))
          throw error;
        await new Promise<void>((resolve) => setTimeout(resolve, RETRY_DELAY_MS));
      }
    }
  }
}
