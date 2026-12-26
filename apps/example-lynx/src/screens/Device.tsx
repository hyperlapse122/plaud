import { batteryModes, fileSize, linkProblem, linkText } from "@plaud/example-core";
import { confirm, showMessage } from "../host/dialogs";
import { texts } from "../texts";
import { useApp, useAppState } from "../ui/AppProvider";
import { Screen } from "../ui/Screen";
import { ActionRow, ChoiceRow, LinkRow, Section, SwitchRow, ValueRow } from "../ui/Section";
import { useAction } from "../ui/useAction";

export function DeviceScreen() {
  const { model, open } = useApp();
  const { link, status, serial, recorder } = useAppState();
  const { isBusy, run } = useAction();
  const modes = status ? batteryModes(status.firmware) : [];
  const isLocked = recorder.phase !== "idle";

  const setUsbDisk = (isOn: boolean): void =>
    run(async () => {
      await model.connected().setUsbDisk(isOn);
      await showMessage(isOn ? texts.usbDiskOnDone : texts.usbDiskOffDone);
    });
  const startFindMy = (): void =>
    run(async () => {
      await model.connected().startFindMyPairing();
      await showMessage(texts.findMyStartNote);
    });
  const resetFindMy = (): void =>
    run(async () => {
      const isSure = await confirm({
        title: texts.findMyResetTitle,
        message: texts.findMyResetText,
        action: texts.remove,
      });
      if (isSure) await model.connected().resetFindMy();
    });

  return (
    <Screen title={texts.device}>
      <Section note={linkProblem(link, texts)}>
        <ValueRow name={texts.connection} value={linkText(link, texts)} />
        {link.phase === "off" ? (
          <ActionRow label={texts.connect} onTap={() => model.connect()} />
        ) : (
          <ActionRow label={texts.disconnect} onTap={() => run(() => model.disconnect())} />
        )}
        {link.phase === "waiting" && <ActionRow label={texts.retry} onTap={() => model.wake()} />}
      </Section>

      <Section
        note={status === null ? texts.deviceOffline : isLocked ? texts.stopRecordingFirst : null}
      >
        {status !== null && !isLocked ? (
          <LinkRow
            name={texts.name}
            onTap={() => open({ screen: "rename" })}
            value={status.name}
          />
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
      </Section>

      {status !== null && status.batteryMode !== null && modes.length > 0 && (
        <Section note={texts.batteryModeNote} title={texts.batteryMode}>
          {modes.map((mode) => (
            <ChoiceRow
              isDisabled={isLocked || isBusy}
              isSelected={mode === status.batteryMode}
              key={mode}
              label={texts.batteryModes[mode]}
              onTap={() => {
                if (mode !== status.batteryMode) run(() => model.connected().setBatteryMode(mode));
              }}
            />
          ))}
        </Section>
      )}

      {status !== null && status.findMy !== null && (
        <Section title={texts.findMy}>
          <ValueRow name={texts.findMy} value={texts.findMyStates[status.findMy]} />
          {!isLocked && status.findMy === "off" && (
            <ActionRow isDisabled={isBusy} label={texts.findMyStart} onTap={startFindMy} />
          )}
          {!isLocked && status.findMy !== "off" && (
            <ActionRow
              isDestructive
              isDisabled={isBusy}
              label={texts.findMyReset}
              onTap={resetFindMy}
            />
          )}
        </Section>
      )}

      {status !== null && status.beacon !== null && (
        <Section note={texts.beaconNote}>
          <SwitchRow
            isDisabled={isBusy}
            isOn={status.beacon}
            label={texts.beacon}
            onChange={(isOn) => run(() => model.connected().setBeacon(isOn))}
          />
        </Section>
      )}

      {status !== null && (
        <Section note={texts.usbDiskNote} title={texts.usbDisk}>
          <ActionRow isDisabled={isBusy} label={texts.usbDiskOn} onTap={() => setUsbDisk(true)} />
          <ActionRow isDisabled={isBusy} label={texts.usbDiskOff} onTap={() => setUsbDisk(false)} />
        </Section>
      )}
    </Screen>
  );
}

function batteryText(battery: { level: number; charging: boolean } | null): string {
  if (battery === null) return texts.unknown;
  return battery.charging ? `${battery.level}% (${texts.charging})` : `${battery.level}%`;
}
