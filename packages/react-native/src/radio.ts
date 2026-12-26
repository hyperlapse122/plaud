import {
  PROTOCOL_VERSION,
  type Radio,
  type RadioProblem,
  base64ToBytes,
  readNoteProAdvertisement,
} from "@hyperlapse122/plaud-protocol";
import { PermissionsAndroid, Platform } from "react-native";
import { BleManager, State } from "react-native-ble-plx";
import { RnBleCentral } from "./central.js";

const STATE_PROBLEMS: Partial<Record<State, RadioProblem>> = {
  [State.PoweredOff]: "bluetoothOff",
  [State.Unauthorized]: "bluetoothDenied",
  [State.Unsupported]: "bluetoothMissing",
};
const ANDROID_12 = 31;

async function hasAndroidPermission(): Promise<boolean> {
  if (Platform.OS !== "android") return true;
  const { BLUETOOTH_SCAN, BLUETOOTH_CONNECT, ACCESS_FINE_LOCATION } =
    PermissionsAndroid.PERMISSIONS;
  // Before Android 12, a scan needs the location permission.
  const needed =
    Platform.Version >= ANDROID_12 ? [BLUETOOTH_SCAN, BLUETOOTH_CONNECT] : [ACCESS_FINE_LOCATION];
  const answers = await PermissionsAndroid.requestMultiple(needed);
  return needed.every((permission) => answers[permission] === PermissionsAndroid.RESULTS.GRANTED);
}

/**
 * Finds Note Pro devices with the Bluetooth of the phone and asks for the permission.
 * Without a manager, the first scan creates one, because iOS shows its permission question at that moment.
 */
export function createReactNativeRadio(given?: BleManager): Radio {
  let manager = given;
  const bleManager = (): BleManager => (manager ??= new BleManager());

  return {
    scan(onDevice, onProblem) {
      let isStopped = false;
      let isScanning = false;
      let stateChange: { remove(): void } | null = null;

      const startScan = (): void => {
        void bleManager()
          .startDeviceScan(null, { allowDuplicates: false }, (error, device) => {
            if (isStopped) return;
            if (error) return onProblem("bluetoothOff");
            const data = device?.manufacturerData
              ? readNoteProAdvertisement(base64ToBytes(device.manufacturerData))
              : null;
            if (!device || data?.protocolVersion !== PROTOCOL_VERSION) return;
            onDevice({
              id: device.id,
              serial: data.serial,
              versionCode: data.versionCode,
              bound: data.bound,
              connect: () => new RnBleCentral(bleManager()).connect(device.id),
            });
          })
          .catch(() => {
            if (!isStopped) onProblem("bluetoothOff");
          });
      };

      const start = async (): Promise<void> => {
        const isGranted = await hasAndroidPermission();
        if (isStopped) return;
        if (!isGranted) return onProblem("bluetoothDenied");
        stateChange = bleManager().onStateChange((state) => {
          if (isStopped) return;
          const problem = STATE_PROBLEMS[state];
          if (problem) onProblem(problem);
          // The system ends a scan when Bluetooth goes off.
          if (state !== State.PoweredOn) isScanning = false;
          else if (!isScanning) {
            isScanning = true;
            startScan();
          }
        }, true);
      };
      void start();

      return () => {
        isStopped = true;
        stateChange?.remove();
        void manager?.stopDeviceScan().catch(() => undefined);
      };
    },
  };
}
