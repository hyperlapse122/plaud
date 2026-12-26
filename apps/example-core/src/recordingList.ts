import type { SourceRecording, StoredRecording } from "@hyperlapse122/plaud-protocol/library";

/** One recording, wherever it is. At least one of the two places has it. */
export interface RecordingItem {
  readonly sessionId: number;
  readonly size: number;
  readonly title: string | null;
  readonly onDevice: boolean;
  /** The copy on the phone. Null when there is none. */
  readonly copy: StoredRecording | null;
}

/** Joins the two places, newest first. Recordings in the trash of the phone are not in the list. */
export function recordingList(
  onDevice: readonly SourceRecording[] | null,
  library: readonly StoredRecording[],
): RecordingItem[] {
  const known = new Map(library.map((recording) => [recording.sessionId, recording]));
  const deviceIds = new Set(onDevice?.map((recording) => recording.sessionId));
  const items: RecordingItem[] = library
    .filter((recording) => recording.state === "stored")
    .map((copy) => ({
      ...summary(copy),
      title: copy.title,
      onDevice: deviceIds.has(copy.sessionId),
      copy,
    }));
  for (const recording of onDevice ?? []) {
    const state = known.get(recording.sessionId)?.state;
    if (state === undefined || state === "purged") {
      items.push({ ...summary(recording), title: null, onDevice: true, copy: null });
    }
  }
  return items.sort((a, b) => b.sessionId - a.sessionId);
}

/** Recordings that the phone never had, or that grew on the device after the last download. */
export function missingRecordings(
  onDevice: readonly SourceRecording[] | null,
  library: readonly StoredRecording[],
): number[] {
  const known = new Map(library.map((recording) => [recording.sessionId, recording]));
  return (onDevice ?? [])
    .filter(({ sessionId, size }) => {
      const recording = known.get(sessionId);
      return recording === undefined || (recording.state === "stored" && recording.size !== size);
    })
    .map((recording) => recording.sessionId);
}

const summary = ({ sessionId, size }: SourceRecording): SourceRecording => ({ sessionId, size });
