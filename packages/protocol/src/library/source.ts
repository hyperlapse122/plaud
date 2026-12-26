export interface SourceRecording {
  /** Start of the recording in Unix seconds. */
  readonly sessionId: number;
  readonly size: number;
}

export interface RecordingChunk {
  readonly offset: number;
  readonly data: Uint8Array;
}

/** A place that holds original recordings: for example a device. */
export interface RecordingSource {
  list(): Promise<readonly SourceRecording[]>;
  /** Yields the file from `startOffset`. It may stop early; the caller then asks again. */
  read(recording: SourceRecording, startOffset: number): AsyncIterable<RecordingChunk>;
  /** Absent when the source is read-only. */
  delete?(sessionId: number): Promise<void>;
}
