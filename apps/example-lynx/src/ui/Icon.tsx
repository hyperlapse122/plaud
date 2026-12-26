import { type Color, palettes } from "./colors";
import { usePhone } from "./phone";

const line = (d: string): string =>
  `<path d="${d}" fill="none" stroke="COLOR" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>`;
const solid = (d: string): string => `<path d="${d}" fill="COLOR"/>`;
const circle = (cx: number, cy: number, r: number): string =>
  `<circle cx="${cx}" cy="${cy}" r="${r}" fill="none" stroke="COLOR" stroke-width="2"/>`;
const dot = (cx: number, cy: number, r: number): string =>
  `<circle cx="${cx}" cy="${cy}" r="${r}" fill="COLOR"/>`;

/** Drawn for this app on a grid of 24 by 24. */
const DRAWINGS = {
  back: line("M15 5L8 12L15 19"),
  forward: line("M9 5L16 12L9 19"),
  check: line("M5 12.5L10 17.5L19 7"),
  record: circle(12, 12, 9) + dot(12, 12, 5),
  recordings: line("M4 10V14M8 6V18M12 3V21M16 7V17M20 10V14"),
  device:
    line(
      "M8 3H16C17.1 3 18 3.9 18 5V19C18 20.1 17.1 21 16 21H8C6.9 21 6 20.1 6 19V5C6 3.9 6.9 3 8 3Z",
    ) +
    dot(12, 8, 1.6) +
    line("M10 17H14"),
  settings: line("M4 7H11M17 7H20M4 17H7M13 17H20") + circle(14, 7, 3) + circle(10, 17, 3),
  play: solid(
    "M8 5.5V18.5C8 19.3 8.9 19.8 9.6 19.3L19 12.8C19.6 12.4 19.6 11.6 19 11.2L9.6 4.7C8.9 4.2 8 4.7 8 5.5Z",
  ),
  pause: line("M8.5 6V18M15.5 6V18"),
  stop: solid(
    "M8 6H16C17.1 6 18 6.9 18 8V16C18 17.1 17.1 18 16 18H8C6.9 18 6 17.1 6 16V8C6 6.9 6.9 6 8 6Z",
  ),
  rewind: line(
    "M5 5V10H10M5.6 10C6.7 6.8 9.6 5 12.5 5C16.6 5 20 8.2 20 12.2C20 16.3 16.6 19.5 12.5 19.5C9.7 19.5 7.3 18 6 15.8",
  ),
  skip: line(
    "M19 5V10H14M18.4 10C17.3 6.8 14.4 5 11.5 5C7.4 5 4 8.2 4 12.2C4 16.3 7.4 19.5 11.5 19.5C14.3 19.5 16.7 18 18 15.8",
  ),
  download: line("M12 4V15M7 10.5L12 15.5L17 10.5M5 20H19"),
  rename: line(
    "M4 20L5 15.5L15.5 5C16.4 4.1 17.8 4.1 18.7 5L19 5.3C19.9 6.2 19.9 7.6 19 8.5L8.5 19L4 20ZM13.5 7L17 10.5",
  ),
  share: line(
    "M12 15V4M8 7.5L12 3.5L16 7.5M7 11H6C4.9 11 4 11.9 4 13V18C4 19.1 4.9 20 6 20H18C19.1 20 20 19.1 20 18V13C20 11.9 19.1 11 18 11H17",
  ),
  trash: line(
    "M4 7H20M9 7V5C9 4.4 9.4 4 10 4H14C14.6 4 15 4.4 15 5V7M6 7L7 19C7.1 19.6 7.5 20 8 20H16C16.5 20 16.9 19.6 17 19L18 7M10 11V16M14 11V16",
  ),
  erase: circle(12, 12, 9) + line("M8 12H16"),
} as const;

export type IconName = keyof typeof DRAWINGS;

export function Icon({
  name,
  color,
  size = 24,
}: {
  readonly name: IconName;
  readonly color: Color;
  readonly size?: number;
}) {
  const value = palettes[usePhone().isDark ? "dark" : "light"][color];
  return (
    <svg
      accessibility-element={false}
      content={`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">${DRAWINGS[name].replaceAll("COLOR", value)}</svg>`}
      style={{ width: `${size}px`, height: `${size}px`, flexShrink: 0 }}
    />
  );
}
