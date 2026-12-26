import { useEffect, useState } from "@lynx-js/react";
import { clock, linkProblem, linkText, recordedMs } from "@plaud/example-core";
import { callHost } from "../host/host";
import { texts } from "../texts";
import { useApp, useAppState } from "./AppProvider";
import { Button } from "./Button";
import { Icon } from "./Icon";
import { Txt, useAnnouncement } from "./Txt";
import { useAction } from "./useAction";

/** Connection and recorder at the top of the list. */
export function RecorderCard() {
  const { model, isSimulated } = useApp();
  const { link, status, recorder } = useAppState();
  const { isBusy, run } = useAction();
  const command = (action: () => Promise<void>): void =>
    run(async () => {
      await action();
      await callHost("tick");
    });
  const problem = linkProblem(link, texts);
  const isWaiting = link.phase === "off" || link.phase === "waiting";
  useAnnouncement(problem ?? linkText(link, texts));

  return (
    <view className="card">
      <view>
        <Txt className="heading">{status?.name ?? "Plaud Note Pro"}</Txt>
        <Txt className="secondary">
          {[
            linkText(link, texts),
            status?.battery && `${status.battery.level}%`,
            isSimulated && texts.simulated,
          ]
            .filter(Boolean)
            .join(" · ")}
        </Txt>
      </view>
      {problem !== null && <Txt className="secondary">{problem}</Txt>}
      {isWaiting && (
        <Button
          label={link.phase === "off" ? texts.connect : texts.retry}
          look="filled"
          onTap={() => (link.phase === "off" ? model.connect() : model.wake())}
        />
      )}
      {link.phase === "connected" && recorder.phase === "idle" && (
        <Button
          icon="record"
          isBusy={isBusy}
          label={texts.record}
          look="danger"
          onTap={() => command(() => model.connected().startRecording())}
        />
      )}
      {recorder.phase !== "idle" && (
        <>
          <RecordedTime />
          <view className="buttons">
            {recorder.phase === "recording" ? (
              <Button
                icon="pause"
                isDisabled={isBusy}
                label={texts.pause}
                onTap={() => command(() => model.connected().pauseRecording())}
              />
            ) : (
              <Button
                icon="record"
                isDisabled={isBusy}
                label={texts.resume}
                onTap={() => command(() => model.connected().resumeRecording())}
              />
            )}
            <Button
              icon="stop"
              isDisabled={isBusy}
              label={texts.stop}
              look="danger"
              onTap={() => command(() => model.connected().stopRecording())}
            />
          </view>
        </>
      )}
    </view>
  );
}

function RecordedTime() {
  const { recorder } = useAppState();
  const [now, setNow] = useState(() => Date.now());
  const isPaused = recorder.phase === "paused";
  const state = isPaused ? texts.paused : texts.recording;
  useAnnouncement(state);
  useEffect(() => {
    setNow(Date.now());
    if (recorder.phase !== "recording") return undefined;
    const timer = setInterval(() => setNow(Date.now()), 500);
    return () => clearInterval(timer);
  }, [recorder]);
  return (
    <view>
      <Txt className="recorded-time">{clock(recordedMs(recorder, now) / 1000)}</Txt>
      <view className="recording-state">
        <Icon
          color={isPaused ? "secondary" : "danger"}
          name={isPaused ? "pause" : "record"}
          size={18}
        />
        <Txt className="secondary">{state}</Txt>
      </view>
    </view>
  );
}
