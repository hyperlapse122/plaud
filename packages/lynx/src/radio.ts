import {
  PROTOCOL_VERSION,
  type Radio,
  type RadioProblem,
  base64ToBytes,
  readNoteProAdvertisement,
} from "@hyperlapse122/plaud-protocol";
import { BleBridge, type BluetoothState, type PlaudBleModule } from "./bridge.js";
import { LynxBleCentral } from "./central.js";

const STATE_PROBLEMS: Record<Exclude<BluetoothState, "on">, RadioProblem> = {
  off: "bluetoothOff",
  denied: "bluetoothDenied",
  missing: "bluetoothMissing",
};

/** Finds Note Pro devices with the Bluetooth of the phone. The first scan asks for the permission. */
export function createLynxRadio(native: PlaudBleModule | undefined): Radio {
  const bridge = BleBridge.of(native);
  const central = new LynxBleCentral(native);

  return {
    scan(onDevice, onProblem) {
      let isStopped = false;
      let isScanning = false;

      const stopScan = (): void => {
        if (!isScanning) return;
        isScanning = false;
        void bridge.stopScan().catch(() => undefined);
      };
      const follow = (state: BluetoothState): void => {
        if (isStopped) return;
        if (state !== "on") {
          stopScan();
          onProblem(STATE_PROBLEMS[state]);
        } else if (!isScanning) {
          isScanning = true;
          bridge.startScan().catch(() => {
            if (!isStopped) onProblem("bluetoothOff");
          });
        }
      };

      const stopListening = bridge.listen((event) => {
        if (isStopped) return;
        if (event.type === "state") follow(event.state);
        if (event.type === "scanFailed") onProblem("bluetoothOff");
        if (event.type !== "device") return;
        const data = readNoteProAdvertisement(base64ToBytes(event.data));
        if (data?.protocolVersion !== PROTOCOL_VERSION) return;
        onDevice({
          id: event.id,
          serial: data.serial,
          versionCode: data.versionCode,
          bound: data.bound,
          connect: () => central.connect(event.id),
        });
      });
      void bridge.call("requestAccess").then(
        (state) => follow(state as BluetoothState),
        () => follow("denied"),
      );

      return () => {
        if (isStopped) return;
        isStopped = true;
        stopListening();
        stopScan();
      };
    },
  };
}
