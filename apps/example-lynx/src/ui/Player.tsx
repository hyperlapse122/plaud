import { useEffect, useState } from "@lynx-js/react";
import { clock } from "@plaud/example-core";
import { showProblem } from "../host/dialogs";
import { callHost } from "../host/host";
import { texts } from "../texts";
import { Control } from "./Control";
import { Icon } from "./Icon";
import { Slider } from "./Slider";
import { Txt } from "./Txt";

const SKIP_SECONDS = 15;
const SPEEDS = [1, 1.25, 1.5, 2];
const POLL_MS = 250;

interface PlayerStatus {
  readonly position: number;
  readonly isPlaying: boolean;
}

interface Props {
  readonly path: string;
  /** From the file, because the players of the phones do not report it right for these files. */
  readonly seconds: number;
}

export function Player({ path, seconds }: Props) {
  const [status, setStatus] = useState<PlayerStatus>({ position: 0, isPlaying: false });
  const [speed, setSpeed] = useState(1);
  const position = Math.min(status.position, seconds);

  const command = (method: string, ...args: readonly unknown[]): void => {
    callHost<PlayerStatus>(method, ...args).then(setStatus, showProblem);
  };
  useEffect(() => {
    command("openPlayer", path);
    return () => void callHost("closePlayer");
  }, [path]);
  useEffect(() => {
    if (!status.isPlaying) return undefined;
    const timer = setInterval(() => command("playerStatus"), POLL_MS);
    return () => clearInterval(timer);
  }, [status.isPlaying]);

  const seek = (target: number): void =>
    command("seekPlayer", Math.max(0, Math.min(target, seconds)));
  const changeSpeed = (): void => {
    const next = SPEEDS[(SPEEDS.indexOf(speed) + 1) % SPEEDS.length] ?? 1;
    setSpeed(next);
    command("setPlayerSpeed", next);
  };

  return (
    <view className="card">
      <view className="slider-area">
        <Slider
          label={texts.position}
          max={seconds}
          onChange={seek}
          value={position}
          valueText={`${clock(position)} / ${clock(seconds)}`}
        />
      </view>
      <view className="times">
        <Txt className="secondary">{clock(position)}</Txt>
        <Txt className="secondary">{clock(seconds)}</Txt>
      </view>
      <view className="controls">
        <view className="control" />
        <Control
          className="control"
          label={texts.back15}
          onTap={() => seek(position - SKIP_SECONDS)}
        >
          <Icon color="accent" name="rewind" size={28} />
          <Txt className="control-label">15</Txt>
        </Control>
        <Control
          className="control control-main"
          label={status.isPlaying ? texts.pause : texts.play}
          onTap={() => command(status.isPlaying ? "pausePlayer" : "startPlayer")}
        >
          <Icon color="on-accent" name={status.isPlaying ? "pause" : "play"} size={32} />
        </Control>
        <Control
          className="control"
          label={texts.forward15}
          onTap={() => seek(position + SKIP_SECONDS)}
        >
          <Icon color="accent" name="skip" size={28} />
          <Txt className="control-label">15</Txt>
        </Control>
        <Control className="control" label={`${texts.speed} ${speed}`} onTap={changeSpeed}>
          <Txt className="link-label">{`${speed}×`}</Txt>
        </Control>
      </view>
    </view>
  );
}
