import { useRef, useState } from "@lynx-js/react";

interface Props {
  readonly label: string;
  /** What a screen reader says for the position. */
  readonly valueText: string;
  readonly value: number;
  readonly max: number;
  onChange(value: number): void;
}

export function Slider({ label, valueText, value, max, onChange }: Props) {
  const width = useRef(1);
  const [dragged, setDragged] = useState<number | null>(null);
  const valueAt = (x: number): number => Math.max(0, Math.min(1, x / width.current)) * max;
  const share = `${max > 0 ? (100 * (dragged ?? value)) / max : 0}%`;
  return (
    <view
      accessibility-element={true}
      accessibility-label={label}
      accessibility-traits="adjustable"
      accessibility-value={valueText}
      bindlayoutchange={(event) => {
        width.current = event.detail.width;
      }}
      bindtouchcancel={() => setDragged(null)}
      bindtouchend={() => {
        if (dragged !== null) onChange(dragged);
        setDragged(null);
      }}
      bindtouchmove={(event) => setDragged(valueAt(event.touches[0]?.x ?? 0))}
      bindtouchstart={(event) => setDragged(valueAt(event.touches[0]?.x ?? 0))}
      className="slider"
      consume-slide-event={[
        [-180, -135],
        [-45, 45],
        [135, 180],
      ]}
    >
      <view className="progress" user-interaction-enabled={false}>
        <view className="progress-done" style={{ width: share }} />
      </view>
      <view className="slider-thumb" style={{ left: share }} user-interaction-enabled={false} />
    </view>
  );
}
