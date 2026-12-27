import {
  DeviceCommands as C,
  NoteProSession,
  RecordingActiveError,
  TransferAbortedError,
  playbackOgg,
  liveOgg,
  isEncryptedAudio,
  decryptAudio,
  type BleConnection,
  type NoteProCredentials,
  type RecordingEntry,
} from "@hyperlapse122/plaud-protocol";
import { requestNotePro } from "./bluetooth.js";
export { requestNotePro, supportsWebBluetooth } from "./bluetooth.js";
export type { NoteProCredentials, RecordingEntry } from "@hyperlapse122/plaud-protocol";

/** Selects a recorder and authenticates it. Call directly from a user gesture. */
export async function connectNotePro(credentials: NoteProCredentials): Promise<WebNotePro> {
  return WebNotePro.open(await requestNotePro(), credentials);
}

export class WebNotePro {
  readonly #key: string;
  private constructor(
    readonly session: NoteProSession,
    key: string,
  ) {
    this.#key = key;
  }
  static async open(
    connection: BleConnection,
    credentials: NoteProCredentials,
  ): Promise<WebNotePro> {
    return new WebNotePro(
      await NoteProSession.open(connection, credentials),
      credentials.privateKeyPem,
    );
  }
  close() {
    return this.session.close();
  }
  state() {
    return this.session.call(C.getState, []);
  }
  battery() {
    return this.session.call(C.getBattery, []);
  }
  listRecordings() {
    return this.session.listRecordings();
  }
  async start() {
    if ((await this.state()).sessionId) throw new RecordingActiveError();
    const reply = await this.session.call(C.startRecording, []);
    if (reply.status || !reply.sessionId) throw new Error("The recorder refused to start");
    return reply.sessionId;
  }
  private async checkActive(id: number) {
    if (!id || (await this.state()).sessionId !== id)
      throw new Error("The active recording changed");
  }
  private async change(id: number, command: typeof C.pauseRecording | typeof C.resumeRecording) {
    await this.checkActive(id);
    const reply = await this.session.call(command, [id]);
    if (reply.status || reply.sessionId !== id) throw new Error("The recorder refused the change");
  }
  pause(id: number) {
    return this.change(id, C.pauseRecording);
  }
  resume(id: number) {
    return this.change(id, C.resumeRecording);
  }
  async stop(id: number) {
    await this.checkActive(id);
    const reply = await this.session.call(C.stopRecording, [], 10000);
    if (reply.sessionId !== id) throw new Error("Unexpected stop response");
    return reply;
  }

  /** Returns a decrypted, single-stream playback copy. Use session.readRecording for the original. */
  async download(entry: RecordingEntry, signal?: AbortSignal): Promise<Blob> {
    if (!Number.isSafeInteger(entry.size) || entry.size <= 0)
      throw new RangeError("Invalid recording size");
    const file = new Uint8Array(entry.size);
    let offset = 0;
    for await (const part of this.session.readRecording(entry, 0, signal)) {
      if (part.offset !== offset || !part.data.length)
        throw new Error("Noncontiguous recording data");
      file.set(part.data, offset);
      offset += part.data.length;
    }
    if (offset !== file.length) throw new Error("Incomplete recording");
    const audio = isEncryptedAudio(file) ? decryptAudio(file, this.#key) : file;
    return new Blob([playbackOgg(audio).slice()], { type: "audio/ogg; codecs=opus" });
  }

  /** Call from a user gesture. Aborting playback leaves the recording active. */
  monitor(
    id: number,
    context: AudioContext,
    signal: AbortSignal,
    onProgress?: (progress: MonitorProgress) => void,
  ) {
    return playLive(this.live(id, signal), context, signal, onProgress);
  }

  /** Each batch is a complete Ogg/Opus file. Reading begins at the recording's start. */
  async *live(id: number, signal?: AbortSignal): AsyncGenerator<Uint8Array> {
    await this.checkActive(id);
    const chunks = this.session.readRecording({ sessionId: id, size: 0 }, 0, signal);
    yield* liveOgg(chunks, this.#key);
  }
}

export interface MonitorProgress {
  readonly stage: "received" | "decoded" | "played";
  readonly seconds: number;
}

/** Plays Ogg batches in order. The caller owns the AudioContext and the recording. */
async function playLive(
  batches: AsyncIterable<Uint8Array>,
  context: AudioContext,
  signal: AbortSignal,
  onProgress?: (progress: MonitorProgress) => void,
): Promise<void> {
  const sources = new Set<AudioBufferSourceNode>();
  const cancel = () => {
    for (const source of sources) source.stop();
  };
  signal.addEventListener("abort", cancel);
  let at = 0,
    seconds = 0;
  try {
    if (signal.aborted) return;
    await context.resume();
    const queued: Promise<void>[] = [];
    for await (const batch of batches) {
      if (signal.aborted) return;
      onProgress?.({ stage: "received", seconds });
      const buffer = await context.decodeAudioData(batch.slice().buffer);
      if (signal.aborted) return;
      const source = context.createBufferSource();
      source.buffer = buffer;
      source.connect(context.destination);
      at = Math.max(at, context.currentTime + 0.04);
      sources.add(source);
      seconds += buffer.duration;
      const end = seconds;
      onProgress?.({ stage: "decoded", seconds });
      queued.push(
        new Promise<void>((resolve) => {
          source.onended = () => {
            sources.delete(source);
            source.disconnect();
            resolve();
            if (!signal.aborted) onProgress?.({ stage: "played", seconds: end });
          };
        }),
      );
      source.start(at);
      at += buffer.duration;
      if (queued.length >= 4) await queued.shift();
    }
    await Promise.all(queued);
  } catch (error) {
    cancel();
    if (!(signal.aborted && error instanceof TransferAbortedError)) throw error;
  } finally {
    signal.removeEventListener("abort", cancel);
  }
}
