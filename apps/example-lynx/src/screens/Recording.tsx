import {
  type RecordingItem,
  fileSize,
  lengthText,
  missingRecordings,
  percent,
  recordingDate,
  recordingList,
  recordingTime,
} from "@plaud/example-core";
import { confirm, showProblem } from "../host/dialogs";
import { callHost } from "../host/host";
import { language, texts } from "../texts";
import { useApp, useAppState } from "../ui/AppProvider";
import { Button } from "../ui/Button";
import { Player } from "../ui/Player";
import { Screen } from "../ui/Screen";
import { Section, ValueRow } from "../ui/Section";
import { Txt } from "../ui/Txt";
import { useAction } from "../ui/useAction";

export function RecordingScreen({ sessionId }: { readonly sessionId: number }) {
  const { onDevice, library } = useAppState();
  const item = recordingList(onDevice, library).find(
    (recording) => recording.sessionId === sessionId,
  );
  if (item) return <Details item={item} />;
  return (
    <Screen hasBack title={texts.recordingTitle}>
      <Txt className="text">{texts.goneTitle}</Txt>
    </Screen>
  );
}

function Details({ item }: { readonly item: RecordingItem }) {
  const { sessionId, copy, onDevice, size } = item;
  const { model, files, open, goBack } = useApp();
  const { link, transfer, failures, recorder, onDevice: deviceList, library } = useAppState();
  const { isBusy, run } = useAction();
  const title = item.title ?? recordingDate(sessionId, language);
  const download = transfer?.sessionId === sessionId ? transfer : null;
  const audio = copy?.audio ?? null;
  const failure =
    failures.get(sessionId) ?? (copy !== null && audio === null ? "notPlayable" : undefined);
  const canDownload =
    onDevice && (audio === null || missingRecordings(deviceList, library).includes(sessionId));
  const isDeviceReady = link.phase === "connected" && recorder.phase === "idle";

  const deleteFromDevice = (): void =>
    run(async () => {
      const isSure = await confirm({
        title: texts.deleteFromDeviceTitle,
        message:
          copy === null
            ? texts.deleteWithoutCopy
            : audio === null
              ? texts.deleteUnplayable
              : texts.deleteWithCopy,
        action: texts.delete,
      });
      if (isSure) await model.deleteFromDevice([sessionId], { withoutCopy: audio === null });
    });

  return (
    <Screen hasBack title={title}>
      {audio !== null && copy?.seconds !== undefined && (
        <Player key={audio} path={files.hostPath(audio)} seconds={copy.seconds} />
      )}
      {failure !== undefined && <Txt className="secondary">{texts.problems[failure]}</Txt>}
      {canDownload && (
        <Button
          icon="download"
          isBusy={download !== null}
          isDisabled={!isDeviceReady}
          label={
            download
              ? texts.downloading(percent(download.bytes, download.size))
              : texts.downloadOne
          }
          look="filled"
          onTap={() => void model.startDownload([sessionId]).catch(showProblem)}
        />
      )}
      <Section>
        <ValueRow
          name={texts.recorded}
          value={`${recordingDate(sessionId, language)} ${recordingTime(sessionId, language)}`}
        />
        <ValueRow name={texts.length} value={lengthText(size, copy, texts)} />
        <ValueRow name={texts.size} value={fileSize(size)} />
        <ValueRow
          name={texts.copies}
          value={copy === null ? texts.copyDevice : onDevice ? texts.copyBoth : texts.copyPhone}
        />
      </Section>
      {copy !== null && (
        <view className="buttons">
          <Button
            icon="rename"
            label={texts.rename}
            onTap={() => open({ screen: "rename", sessionId })}
          />
          <Button
            icon="share"
            isDisabled={audio === null || isBusy}
            label={texts.share}
            onTap={() => {
              if (audio !== null) run(() => callHost("share", files.hostPath(audio)));
            }}
          />
        </view>
      )}
      {copy !== null && (
        <Button
          icon="trash"
          isDisabled={isBusy}
          label={texts.moveToTrash}
          onTap={() =>
            run(async () => {
              await model.moveToTrash(sessionId);
              goBack();
            })
          }
        />
      )}
      {onDevice && (
        <Button
          icon="erase"
          isDisabled={isBusy || !isDeviceReady || download !== null}
          label={texts.deleteFromDevice}
          onTap={deleteFromDevice}
        />
      )}
    </Screen>
  );
}
