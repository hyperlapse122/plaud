import { AUDIO_HEADER_SIZE, isEncryptedAudio, parseAudioHeader } from "../audio.js";
import { type LibraryFiles, sameBytes } from "./files.js";
import type { RecordingLibrary } from "./library.js";
import type { RecordingSource, SourceRecording } from "./source.js";

const ATTEMPTS = 3;

export type SyncResult =
  | {
      readonly sessionId: number;
      readonly result: "added";
      readonly resumedFrom: number;
      readonly audioError: string | null;
    }
  | { readonly sessionId: number; readonly result: "unchanged"; readonly audioError: string | null }
  | { readonly sessionId: number; readonly result: "deleted here" }
  | { readonly sessionId: number; readonly result: "failed"; readonly error: string };

export interface SyncOptions {
  /** Default: every recording on the source. */
  readonly sessionIds?: readonly number[];
  readonly onProgress?: (sessionId: number, bytes: number, size: number) => void;
}

/** Downloads to `path`, continuing after the bytes that an earlier attempt left there. */
async function download(
  files: LibraryFiles,
  source: RecordingSource,
  recording: SourceRecording,
  path: string,
  onProgress: SyncOptions["onProgress"],
): Promise<void> {
  let problem = "the source sent no data";
  for (let attempt = 0; attempt < ATTEMPTS; attempt++) {
    if (((await files.size(path)) ?? 0) > recording.size) await files.remove(path);
    const file = await files.openAppend(path);
    try {
      if (file.size < recording.size) {
        for await (const chunk of source.read(recording, file.size)) {
          if (chunk.offset !== file.size)
            throw new Error(`expected offset ${file.size}, got ${chunk.offset}`);
          await file.append(chunk.data);
          onProgress?.(recording.sessionId, file.size, recording.size);
        }
      }
      problem = `got ${file.size} of ${recording.size} bytes`;
    } catch (error) {
      problem = (error as Error).message;
    } finally {
      await file.close();
    }
    if (file.size === recording.size) return;
  }
  throw new Error(problem);
}

/** The part after the header, which changes while a recording grows. */
const body = (original: Uint8Array, end = original.length) =>
  original.subarray(AUDIO_HEADER_SIZE, end);

async function syncOne(
  source: RecordingSource,
  library: RecordingLibrary,
  recording: SourceRecording,
  onProgress: SyncOptions["onProgress"],
): Promise<SyncResult> {
  const { sessionId, size } = recording;
  const known = library.get(sessionId);
  if (known !== undefined && known.state !== "stored") return { sessionId, result: "deleted here" };
  const path = library.originalPath(sessionId);
  const local = await library.files.read(path);
  const intact = await library.intactOriginal(sessionId);
  const problem = intact && library.audioProblem(intact);
  if (intact?.length === size && problem?.kind !== "damaged") {
    if (problem || known?.audio) {
      return { sessionId, result: "unchanged", audioError: problem?.message ?? null };
    }
    // The key did not open the original when it was added, but the key of now does.
    const { audioError } = await library.add(sessionId, intact);
    return { sessionId, result: "unchanged", audioError };
  }
  const expected = Math.max(known?.size ?? 0, local?.length ?? 0);
  if (size < expected)
    throw new Error(`the device file has ${size} bytes, but the library file has ${expected}`);

  // The size is in the name because a recording that grew is a different file.
  const partial = `${path}.${size}.part`;
  const resumedFrom = (await library.files.size(partial)) ?? 0;
  await download(library.files, source, recording, partial, onProgress);
  const original = await library.files.read(partial);
  if (original === null) throw new Error("the downloaded file is gone");
  const reject = async (message: string): Promise<never> => {
    await library.files.remove(partial);
    throw new Error(message);
  };
  if (isEncryptedAudio(original) && !parseAudioHeader(original).crcMatches)
    await reject("the file header is damaged");
  if (local || known?.audio) {
    const continues = intact !== null && sameBytes(body(original, intact.length), body(intact));
    if (continues && intact.length === size) {
      await library.files.remove(partial);
      return { sessionId, result: "unchanged", audioError: problem?.message ?? null };
    }
    if (intact && !problem && !continues)
      await reject("the device file does not continue the file in the library");
    const replacement = library.audioProblem(original);
    if (!continues && replacement && !(local && sameBytes(local, original))) {
      await reject(
        `the library files stay as they are, because the device file is not playable: ${replacement.message}`,
      );
    }
  }
  await library.files.move(partial, path);
  const { audioError } = await library.add(sessionId, original);
  return { sessionId, result: "added", resumedFrom, audioError };
}

/** Copies new recordings from the source into the library. A failure does not stop the other recordings. */
export async function syncRecordings(
  source: RecordingSource,
  library: RecordingLibrary,
  options: SyncOptions = {},
): Promise<SyncResult[]> {
  const available = await source.list();
  const selected = options.sessionIds ?? available.map((recording) => recording.sessionId);
  const results: SyncResult[] = [];
  for (const sessionId of selected) {
    const recording = available.find((item) => item.sessionId === sessionId);
    try {
      if (!recording) throw new Error("the recording is not on the device");
      results.push(await syncOne(source, library, recording, options.onProgress));
    } catch (error) {
      results.push({ sessionId, result: "failed", error: (error as Error).message });
    }
  }
  return results;
}

export interface CleanupRule {
  /** Keep recordings that started within this many days. */
  readonly keepDays?: number;
  /** Always keep this many of the newest recordings. */
  readonly keepNewest?: number;
  readonly now?: Date;
}

export interface DeletePlan {
  readonly delete: readonly SourceRecording[];
  readonly keep: readonly {
    readonly sessionId: number;
    readonly reason: "recent" | "no verified copy";
  }[];
}

/** Chooses device recordings that are old enough and have a verified copy in the library. It deletes nothing. */
export async function planCleanup(
  source: RecordingSource,
  library: RecordingLibrary,
  rule: CleanupRule = {},
): Promise<DeletePlan> {
  const { keepDays = 0, keepNewest = 0, now = new Date() } = rule;
  if (!(keepDays >= 0 && keepNewest >= 0))
    throw new RangeError("keepDays and keepNewest must be 0 or more");
  const newestFirst = [...(await source.list())].sort((a, b) => b.sessionId - a.sessionId);
  const limit = now.getTime() / 1000 - keepDays * 86400;
  const plan = { delete: [] as SourceRecording[], keep: [] as DeletePlan["keep"][number][] };
  for (const [index, recording] of newestFirst.entries()) {
    const { sessionId, size } = recording;
    if (index < keepNewest || sessionId > limit) plan.keep.push({ sessionId, reason: "recent" });
    else if (await library.hasVerifiedCopy(sessionId, size)) plan.delete.push(recording);
    else plan.keep.push({ sessionId, reason: "no verified copy" });
  }
  return plan;
}

export interface DeleteOptions {
  readonly withoutCopy?: boolean;
}

/** The library cannot replace the recording, so deleting it from the device would lose it. */
export class NoVerifiedCopyError extends Error {
  constructor(sessionId: number) {
    super(`recording ${sessionId} has no verified copy in the library; nothing was deleted`);
    this.name = "NoVerifiedCopyError";
  }
}

/** Throws unless `deleteFromSource` may delete every one of these recordings. It deletes nothing. */
export async function checkDelete(
  source: RecordingSource,
  library: RecordingLibrary,
  sessionIds: readonly number[],
  { withoutCopy = false }: DeleteOptions = {},
): Promise<void> {
  if (!source.delete) throw new Error("this source is read-only");
  const available = await source.list();
  for (const sessionId of sessionIds) {
    const recording = available.find((item) => item.sessionId === sessionId);
    if (!recording) throw new Error(`recording ${sessionId} is not on the device`);
    if (!withoutCopy && !(await library.hasVerifiedCopy(sessionId, recording.size))) {
      throw new NoVerifiedCopyError(sessionId);
    }
  }
}

/**
 * Deletes recordings from the device, which moves them to its own trash. Each one needs a verified copy in the library,
 * unless `withoutCopy` is set. Stops at the first recording that the device does not remove.
 */
export async function deleteFromSource(
  source: RecordingSource,
  library: RecordingLibrary,
  sessionIds: readonly number[],
  options: DeleteOptions = {},
): Promise<number[]> {
  await checkDelete(source, library, sessionIds, options);
  const deleted: number[] = [];
  for (const sessionId of sessionIds) {
    try {
      await source.delete?.(sessionId);
      if ((await source.list()).some((item) => item.sessionId === sessionId))
        throw new Error("the device still lists it");
    } catch (error) {
      const done = deleted.join(", ") || "none";
      throw new Error(
        `deleting ${sessionId} failed: ${(error as Error).message}. Deleted before it: ${done}`,
      );
    }
    deleted.push(sessionId);
  }
  return deleted;
}
