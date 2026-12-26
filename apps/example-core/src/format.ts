import type { StoredRecording } from "@hyperlapse122/plaud-protocol/library";
import type { Language, Texts } from "./texts";

const twoDigits = (value: number): string => String(value).padStart(2, "0");

const EN_DAYS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const EN_MONTHS =
  "January February March April May June July August September October November December".split(
    " ",
  );
const KO_DAYS = "일월화수목금토";

interface DateFormat {
  date(date: Date): string;
  dateWithYear(date: Date): string;
  time(date: Date): string;
}

const hour12 = (date: Date): number => date.getHours() % 12 || 12;

/** Written by hand, because not every JavaScript engine for apps has `Intl`. */
const DATE_FORMATS: Readonly<Record<Language, DateFormat>> = {
  en: {
    date: (date) => `${EN_DAYS[date.getDay()]}, ${EN_MONTHS[date.getMonth()]} ${date.getDate()}`,
    dateWithYear: (date) =>
      `${EN_MONTHS[date.getMonth()]} ${date.getDate()}, ${date.getFullYear()}`,
    time: (date) =>
      `${hour12(date)}:${twoDigits(date.getMinutes())} ${date.getHours() < 12 ? "AM" : "PM"}`,
  },
  ko: {
    date: (date) => `${date.getMonth() + 1}월 ${date.getDate()}일 (${KO_DAYS[date.getDay()]})`,
    dateWithYear: (date) => `${date.getFullYear()}년 ${date.getMonth() + 1}월 ${date.getDate()}일`,
    time: (date) =>
      `${date.getHours() < 12 ? "오전" : "오후"} ${hour12(date)}:${twoDigits(date.getMinutes())}`,
  },
};

/** The device names a recording by its start time in seconds. */
export function recordingDate(sessionId: number, language: Language): string {
  const date = new Date(sessionId * 1000);
  const format = DATE_FORMATS[language];
  return date.getFullYear() === new Date().getFullYear()
    ? format.date(date)
    : format.dateWithYear(date);
}

export function recordingTime(sessionId: number, language: Language): string {
  return DATE_FORMATS[language].time(new Date(sessionId * 1000));
}

export function clock(seconds: number): string {
  const whole = Math.max(0, Math.floor(seconds));
  const parts = [Math.floor(whole / 60) % 60, whole % 60].map(twoDigits);
  const hours = Math.floor(whole / 3600);
  return hours > 0 ? [hours, ...parts].join(":") : parts.join(":");
}

export function fileSize(bytes: number): string {
  if (bytes >= 1e9) return `${(bytes / 1e9).toFixed(1)} GB`;
  if (bytes >= 1e6) return `${(bytes / 1e6).toFixed(1)} MB`;
  return `${Math.ceil(bytes / 1e3)} KB`;
}

/** The size of a Note Pro file grows by about this much each second. */
const FILE_BYTES_PER_SECOND = 4268;

/** Exact with a copy on the phone, and estimated from the size without one. */
export function lengthText(size: number, copy: StoredRecording | null, texts: Texts): string {
  return copy?.seconds === undefined
    ? texts.about(clock(size / FILE_BYTES_PER_SECOND))
    : clock(copy.seconds);
}

export function percent(part: number, whole: number): number {
  return whole > 0 ? Math.floor((100 * part) / whole) : 0;
}
