import { memo } from "@lynx-js/react";
import {
  type RecordingItem,
  lengthText,
  recordingDate,
  recordingTime,
} from "@plaud/example-core";
import { language, texts } from "../texts";
import { Control } from "./Control";
import { Icon } from "./Icon";
import { Txt } from "./Txt";

interface Props {
  readonly item: RecordingItem;
  /** What happens with the recording now, or null. */
  readonly note: string | null;
  readonly percent: number | null;
  readonly place: string;
  readonly onOpen: (sessionId: number) => void;
}

export const RecordingRow = memo(function RecordingRow({
  item,
  note,
  percent,
  place,
  onOpen,
}: Props) {
  const { sessionId, size, title, copy } = item;
  const date = recordingDate(sessionId, language);
  const details = [
    title === null ? null : date,
    recordingTime(sessionId, language),
    lengthText(size, copy, texts),
  ].filter((detail) => detail !== null);
  return (
    <Control
      className={`row recording ${place}`}
      label={[title ?? date, ...details, note].filter(Boolean).join(", ")}
      onTap={() => onOpen(sessionId)}
    >
      <view className="row-main">
        <Txt className="row-title" maxLines={2}>
          {title ?? date}
        </Txt>
        <Txt className="secondary">{details.join(" · ")}</Txt>
        {note !== null && <Txt className="secondary">{note}</Txt>}
        {percent !== null && (
          <view className="progress" style={{ marginTop: "4px" }}>
            <view className="progress-done" style={{ width: `${percent}%` }} />
          </view>
        )}
      </view>
      {copy === null ? (
        <Icon color="accent" name="download" size={22} />
      ) : (
        <Icon color="secondary" name="forward" size={18} />
      )}
    </Control>
  );
});
