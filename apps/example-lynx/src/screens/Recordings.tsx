import { useCallback, useMemo } from "@lynx-js/react";
import { type RecordingItem, missingRecordings, percent, recordingList } from "@plaud/example-core";
import { showProblem } from "../host/dialogs";
import { texts, words } from "../texts";
import { useApp, useAppState } from "../ui/AppProvider";
import { RecorderCard } from "../ui/RecorderCard";
import { RecordingRow } from "../ui/RecordingRow";
import { Screen } from "../ui/Screen";
import { Spinner } from "../ui/Spinner";
import { Txt } from "../ui/Txt";

export function RecordingsScreen() {
  const { model, open } = useApp();
  const { onDevice, listProblem, library, transfer, failures, link, recorder } = useAppState();
  const items = useMemo(() => recordingList(onDevice, library), [onDevice, library]);
  const isConnected = link.phase === "connected";
  const connectedNote = listProblem === null ? texts.noRecordingsHint : texts.problems[listProblem];
  const emptyNote = isConnected ? connectedNote : texts.noRecordingsOffline;
  const canDownload =
    isConnected && recorder.phase === "idle" && missingRecordings(onDevice, library).length > 0;

  const openRecording = useCallback(
    (sessionId: number) => open({ screen: "recording", sessionId }),
    [open],
  );
  const refresh = (): void => {
    model
      .refresh()
      .catch(showProblem)
      .finally(() =>
        lynx.createSelectorQuery().select("#refresh").invoke({ method: "finishRefresh" }).exec(),
      );
  };
  const progressOf = (item: RecordingItem): number | null =>
    transfer?.sessionId === item.sessionId ? percent(transfer.bytes, transfer.size) : null;
  const noteFor = (item: RecordingItem): string | null => {
    const progress = progressOf(item);
    if (progress !== null) return texts.downloading(progress);
    const failure = failures.get(item.sessionId);
    if (failure !== undefined) return texts.problems[failure];
    return item.copy === null ? texts.onDeviceOnly : null;
  };
  const action = transfer
    ? { label: texts.stopDownload, onTap: () => model.cancelDownload() }
    : canDownload
      ? {
          label: texts.downloadAll,
          onTap: () => void model.startDownload().catch(showProblem),
        }
      : null;

  return (
    <Screen action={action} isList title={texts.recordings}>
      <refresh
        bindstartrefresh={refresh}
        className="scroll"
        enable-refresh={isConnected}
        id="refresh"
      >
        <refresh-header className="refresh-header">
          <Spinner />
          <Txt className="secondary">{words.refresh}</Txt>
        </refresh-header>
        <list
          className="scroll"
          list-type="single"
          scroll-orientation="vertical"
          span-count={1}
          style={{ height: "100%" }}
        >
          <list-item estimated-main-axis-size-px={150} item-key="recorder" key="recorder">
            <view className="list-item" style={{ paddingTop: "8px", paddingBottom: "16px" }}>
              <RecorderCard />
            </view>
          </list-item>
          {items.length === 0 && (
            <list-item estimated-main-axis-size-px={120} item-key="empty" key="empty">
              <view className="empty">
                <Txt className="heading centered">
                  {isConnected && listProblem !== null ? texts.noList : texts.noRecordings}
                </Txt>
                <Txt className="secondary centered">{emptyNote}</Txt>
              </view>
            </list-item>
          )}
          {items.map((item, index) => (
            <list-item
              estimated-main-axis-size-px={72}
              item-key={String(item.sessionId)}
              key={String(item.sessionId)}
            >
              <view className="list-item">
                <RecordingRow
                  item={item}
                  note={noteFor(item)}
                  onOpen={openRecording}
                  percent={progressOf(item)}
                  place={[
                    index === 0 ? "list-first" : "row-divided",
                    index === items.length - 1 && "list-last",
                  ]
                    .filter(Boolean)
                    .join(" ")}
                />
              </view>
            </list-item>
          ))}
        </list>
      </refresh>
    </Screen>
  );
}
