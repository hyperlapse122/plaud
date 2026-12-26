import { fileSize } from "@plaud/example-core";
import { FieldGroup, Host, Switch } from "@expo/ui";
import { useRouter } from "expo-router";
import { Alert } from "react-native";
import { useApp, useAppState } from "@/ui/AppProvider";
import { actionRow, footer, linkRow } from "@/ui/Field";
import { texts } from "@/ui/texts";
import { confirm, showProblem, useAction } from "@/ui/useAction";

export default function SettingsScreen() {
  const { model, isSimulated, setSimulated } = useApp();
  const { autoDownload, library } = useAppState();
  const router = useRouter();
  const { run } = useAction();
  const trashed = library.filter((recording) => recording.state === "trashed").length;

  const freeUp = (): void =>
    run(async () => {
      const recordings = await model.findDeletable();
      if (recordings.length === 0) return Alert.alert(texts.freeUpNothing);
      const bytes = recordings.reduce((sum, recording) => sum + recording.size, 0);
      confirm(
        texts.freeUpTitle(recordings.length),
        texts.freeUpText(fileSize(bytes)),
        texts.delete,
        () => run(() => model.deleteFromDevice(recordings.map((recording) => recording.sessionId))),
      );
    });
  const checkFirmware = (): void =>
    run(async () => {
      const version = await model.findFirmwareUpdate();
      if (version === null) return Alert.alert(texts.firmwareCurrent);
      Alert.alert(texts.firmwareAvailable(version), texts.firmwareNote);
    });

  return (
    <Host style={{ flex: 1 }}>
      <FieldGroup>
        <FieldGroup.Section>
          <Switch
            label={texts.autoDownload}
            onValueChange={(on) => void model.setAutoDownload(on).catch(showProblem)}
            value={autoDownload}
          />
          {footer(texts.autoDownloadNote)}
        </FieldGroup.Section>

        <FieldGroup.Section title={texts.storage}>
          {linkRow(texts.trash, String(trashed), () => router.push("/trash"))}
          {actionRow(texts.freeUp, freeUp)}
          {footer(texts.freeUpNote)}
        </FieldGroup.Section>

        <FieldGroup.Section title={texts.firmware}>
          {actionRow(texts.checkFirmware, checkFirmware)}
          {footer(texts.firmwareNote)}
        </FieldGroup.Section>

        {isSimulated ? (
          <FieldGroup.Section title={texts.simulated}>
            {actionRow(texts.leaveSimulator, () => setSimulated(false))}
            {footer(texts.simulatedNote)}
          </FieldGroup.Section>
        ) : (
          <FieldGroup.Section title={texts.account}>
            {actionRow(texts.forgetDevice, () =>
              confirm(texts.forgetDeviceTitle, texts.forgetDeviceText, texts.forgetDevice, () =>
                run(() => model.forgetDevice()),
              ),
            )}
            {actionRow(
              texts.signOut,
              () =>
                confirm(texts.signOutTitle, texts.signOutText, texts.signOut, () =>
                  run(() => model.signOut()),
                ),
              { isDestructive: true },
            )}
          </FieldGroup.Section>
        )}
      </FieldGroup>
    </Host>
  );
}
