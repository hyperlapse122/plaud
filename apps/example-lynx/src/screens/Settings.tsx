import { fileSize } from "@plaud/example-core";
import { confirm, showMessage, showProblem } from "../host/dialogs";
import { texts } from "../texts";
import { useApp, useAppState } from "../ui/AppProvider";
import { Screen } from "../ui/Screen";
import { ActionRow, LinkRow, Section, SwitchRow } from "../ui/Section";
import { useAction } from "../ui/useAction";

export function SettingsScreen() {
  const { model, isSimulated, setSimulated, open } = useApp();
  const { autoDownload, library } = useAppState();
  const { isBusy, run } = useAction();
  const trashed = library.filter((recording) => recording.state === "trashed").length;

  const freeUp = (): void =>
    run(async () => {
      const recordings = await model.findDeletable();
      if (recordings.length === 0) return showMessage(texts.freeUpNothing);
      const bytes = recordings.reduce((sum, recording) => sum + recording.size, 0);
      const isSure = await confirm({
        title: texts.freeUpTitle(recordings.length),
        message: texts.freeUpText(fileSize(bytes)),
        action: texts.delete,
      });
      if (isSure) await model.deleteFromDevice(recordings.map((recording) => recording.sessionId));
    });
  const checkFirmware = (): void =>
    run(async () => {
      const version = await model.findFirmwareUpdate();
      if (version === null) return showMessage(texts.firmwareCurrent);
      return showMessage(texts.firmwareAvailable(version), texts.firmwareNote);
    });
  const forgetDevice = (): void =>
    run(async () => {
      const isSure = await confirm({
        title: texts.forgetDeviceTitle,
        message: texts.forgetDeviceText,
        action: texts.forgetDevice,
      });
      if (isSure) await model.forgetDevice();
    });
  const signOut = (): void =>
    run(async () => {
      const isSure = await confirm({
        title: texts.signOutTitle,
        message: texts.signOutText,
        action: texts.signOut,
      });
      if (isSure) await model.signOut();
    });

  return (
    <Screen title={texts.settings}>
      <Section note={texts.autoDownloadNote}>
        <SwitchRow
          isOn={autoDownload}
          label={texts.autoDownload}
          onChange={(isOn) => void model.setAutoDownload(isOn).catch(showProblem)}
        />
      </Section>
      <Section note={texts.freeUpNote} title={texts.storage}>
        <LinkRow
          name={texts.trash}
          onTap={() => open({ screen: "trash" })}
          value={String(trashed)}
        />
        <ActionRow isDisabled={isBusy} label={texts.freeUp} onTap={freeUp} />
      </Section>
      <Section note={texts.firmwareNote} title={texts.firmware}>
        <ActionRow isDisabled={isBusy} label={texts.checkFirmware} onTap={checkFirmware} />
      </Section>
      {isSimulated && (
        <Section note={texts.simulatedNote} title={texts.simulated}>
          <ActionRow label={texts.leaveSimulator} onTap={() => run(() => setSimulated(false))} />
        </Section>
      )}
      <Section title={texts.account}>
        <ActionRow isDisabled={isBusy} label={texts.forgetDevice} onTap={forgetDevice} />
        <ActionRow isDestructive isDisabled={isBusy} label={texts.signOut} onTap={signOut} />
      </Section>
    </Screen>
  );
}
