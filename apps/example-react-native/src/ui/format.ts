import * as core from "@plaud/example-core";
import { language, texts } from "./texts";

export const recordingDate = (sessionId: number): string => core.recordingDate(sessionId, language);
export const recordingTime = (sessionId: number): string => core.recordingTime(sessionId, language);
export const lengthText = (size: number, copy: core.RecordingItem["copy"]): string =>
  core.lengthText(size, copy, texts);
