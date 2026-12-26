import {
  type BatteryMode,
  batteryModes,
  fileSize,
  linkProblem,
  linkText,
} from "@plaud/example-core";
import { FieldGroup, Host, Picker, Switch } from "@expo/ui";
import { useRouter } from "expo-router";
import { Alert } from "react-native";
import { useApp, useAppState } from "@/ui/AppProvider";
import { ValueRow, actionRow, footer, linkRow } from "@/ui/Field";
import { texts } from "@/ui/texts";
import { confirm, useAction } from "@/ui/useAction";

export default function DeviceScreen() {
  const { model } = useApp();
  const { link, status, serial, recorder } = useAppState();
  const router = useRouter();
  const { isBusy, run } = useAction();
  const problem = linkProblem(link, texts);
  const modes = status ? batteryModes(status.firmware) : [];
  const isLocked = recorder.phase !== "idle";

  const setUsbDisk = (on: boolean): void =>
    run(async () => {
      await model.connected().setUsbDisk(on);
      Alert.alert(on ? texts.usbDiskOnDone : texts.usbDiskOffDone);
    });

  return (
    <Host style={{ flex: 1 }}>
      <FieldGroup>
        <FieldGroup.Section>
          <ValueRow name={texts.connection} value={linkText(link, texts)} />
          {link.phase === "off"
            ? actionRow(texts.connect, () => model.connect())
            : actionRow(texts.disconnect, () => run(() => model.disconnect()))}
          {link.phase === "waiting" && actionRow(texts.retry, () => model.wake())}
          {footer(problem)}
        </FieldGroup.Section>

        <FieldGroup.Section>
          {status !== null && !isLocked ? (
            linkRow(texts.name, status.name, () => router.push("/rename"))
          ) : (
            <ValueRow name={texts.name} value={status?.name ?? texts.unknown} />
          )}
          <ValueRow name={texts.battery} value={batteryText(status?.battery ?? null)} />
          <ValueRow
            name={texts.freeSpace}
            value={
              status?.storage
                ? texts.freeOf(
                    fileSize(status.storage.freeBytes),
                    fileSize(status.storage.totalBytes),
                  )
                : texts.unknown
            }
          />
          <ValueRow name={texts.firmware} value={status ? `V${status.firmware}` : texts.unknown} />
          <ValueRow name={texts.serialNumber} value={serial ?? texts.unknown} />
          {footer(
            status === null ? texts.deviceOffline : isLocked ? texts.stopRecordingFirst : null,
          )}
        </FieldGroup.Section>

        {status !== null && status.batteryMode !== null && modes.length > 0 && (
          <FieldGroup.Section title={texts.batteryMode}>
            <Picker<BatteryMode>
              accessibilityLabel={texts.batteryMode}
              enabled={!isLocked && !isBusy}
              onValueChange={(mode) => {
                if (mode !== status.batteryMode) run(() => model.connected().setBatteryMode(mode));
              }}
              selectedValue={status.batteryMode}
            >
              {modes.map((mode) => (
                <Picker.Item key={mode} label={texts.batteryModes[mode]} value={mode} />
              ))}
            </Picker>
            {footer(texts.batteryModeNote)}
          </FieldGroup.Section>
        )}

        {status !== null && status.findMy !== null && (
          <FieldGroup.Section title={texts.findMy}>
            <ValueRow name={texts.findMy} value={texts.findMyStates[status.findMy]} />
            {!isLocked &&
              status.findMy === "off" &&
              actionRow(texts.findMyStart, () =>
                run(async () => {
                  await model.connected().startFindMyPairing();
                  Alert.alert(texts.findMyStartNote);
                }),
              )}
            {!isLocked &&
              status.findMy !== "off" &&
              actionRow(
                texts.findMyReset,
                () =>
                  confirm(texts.findMyResetTitle, texts.findMyResetText, texts.remove, () =>
                    run(() => model.connected().resetFindMy()),
                  ),
                { isDestructive: true },
              )}
          </FieldGroup.Section>
        )}

        {status !== null && status.beacon !== null && (
          <FieldGroup.Section>
            <Switch
              disabled={isBusy}
              label={texts.beacon}
              onValueChange={(on) => run(() => model.connected().setBeacon(on))}
              value={status.beacon}
            />
            {footer(texts.beaconNote)}
          </FieldGroup.Section>
        )}

        {status !== null && (
          <FieldGroup.Section title={texts.usbDisk}>
            {actionRow(texts.usbDiskOn, () => setUsbDisk(true))}
            {actionRow(texts.usbDiskOff, () => setUsbDisk(false))}
            {footer(texts.usbDiskNote)}
          </FieldGroup.Section>
        )}
      </FieldGroup>
    </Host>
  );
}

function batteryText(battery: { level: number; charging: boolean } | null): string {
  if (battery === null) return texts.unknown;
  return battery.charging ? `${battery.level}% (${texts.charging})` : `${battery.level}%`;
}
