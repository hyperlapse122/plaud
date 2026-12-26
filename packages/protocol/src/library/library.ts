import { sha256 as hash } from "@noble/hashes/sha2.js";
import { hexBytes, utf8Decode, utf8Encode } from "../bytes.js";
import { playbackOgg, oggDurationSeconds } from "../ogg.js";
import type { Decrypt } from "./decrypt.js";
import { type LibraryFiles, sameBytes } from "./files.js";

export type Layout = "day" | "month" | "flat";

export interface StoredRecording {
  readonly sessionId: number;
  readonly size: number;
  /** Hash of the original file. */
  readonly sha256: string;
  readonly title: string | null;
  /** Length of the audio. Missing without playable audio. */
  readonly seconds?: number;
  /** Playable file, relative to the library. Null when the original could not be decrypted. */
  readonly audio: string | null;
  /** `purged` files are gone, but sync still skips the recording. */
  readonly state: "stored" | "trashed" | "purged";
}

interface Manifest {
  readonly version: 1;
  layout: Layout;
  recordings: Record<string, StoredRecording>;
}

export interface FileResult {
  readonly sessionId: number;
  /** `unplayable` means that the change is stored, but that the original gives no playable file. */
  readonly result: "done" | "unchanged" | "unplayable" | "conflict" | "missing" | "failed";
  readonly path: string;
  readonly error?: string;
}

export interface AudioProblem {
  /** `unsupported` means that the key does not open the file. */
  readonly kind: "unsupported" | "damaged";
  readonly message: string;
}

export const sha256 = (data: Uint8Array): string => hexBytes(hash(data));

const isControl = (character: string): boolean =>
  character < " " || (character >= "\u007f" && character <= "\u009f");

/** The JavaScript engine of Lynx has no `normalize`. */
const composed = (text: string): string =>
  typeof text.normalize === "function" ? text.normalize("NFC") : text;

export function cleanTitle(title: string): string | null {
  const clean = Array.from(composed(title), (character) => (isControl(character) ? " " : character))
    .join("")
    .replace(/[/\\:*?"<>|]+/gu, " ")
    .replace(/\s+/g, " ")
    .replace(/^[. ]+|[. ]+$/g, "");
  return Array.from(clean).slice(0, 60).join("").trim() || null;
}

/** Local time of the recording, for example `2026-12-26_15-35-23 Title.ogg`. */
export function audioName(sessionId: number, title: string | null): string {
  const date = new Date(sessionId * 1000);
  const two = (value: number): string => String(value).padStart(2, "0");
  const day = `${date.getFullYear()}-${two(date.getMonth() + 1)}-${two(date.getDate())}`;
  const time = `${two(date.getHours())}-${two(date.getMinutes())}-${two(date.getSeconds())}`;
  return `${day}_${time}${title === null ? "" : ` ${title}`}.ogg`;
}

function audioPath(sessionId: number, title: string | null, layout: Layout): string {
  const name = audioName(sessionId, title);
  if (layout === "flat") return `audio/${name}`;
  if (layout === "month") return `audio/${name.slice(0, 7)}/${name}`;
  return `audio/${name.slice(0, 7)}/${name.slice(0, 10)}/${name}`;
}

/**
 * Recordings in one folder: `originals/` holds the device files, `audio/` the playable ones, `trash/` deleted ones,
 * and `library.json` the index. Use one process at a time.
 */
export class RecordingLibrary {
  /** Ends when the running change ends. Changes run one at a time, because they share files and the index. */
  private lastChange: Promise<unknown> = Promise.resolve();

  private constructor(
    readonly files: LibraryFiles,
    private readonly manifest: Manifest,
    private readonly decrypt: Decrypt,
  ) {}

  static async open(files: LibraryFiles, decrypt: Decrypt): Promise<RecordingLibrary> {
    const text = await files.read("library.json");
    const manifest: Manifest = text
      ? JSON.parse(utf8Decode(text))
      : { version: 1, layout: "day", recordings: {} };
    if (manifest.version !== 1)
      throw new Error(`unsupported library version ${String(manifest.version)}`);
    return new RecordingLibrary(files, manifest, decrypt);
  }

  get layout(): Layout {
    return this.manifest.layout;
  }

  recordings(): StoredRecording[] {
    return Object.values(this.manifest.recordings).sort((a, b) => a.sessionId - b.sessionId);
  }

  get(sessionId: number): StoredRecording | undefined {
    return this.manifest.recordings[sessionId];
  }

  originalPath(sessionId: number): string {
    return `originals/${sessionId}.bin`;
  }

  private trashPath(sessionId: number, extension: "bin" | "ogg"): string {
    return `trash/${sessionId}.${extension}`;
  }

  stored(sessionId: number, state: StoredRecording["state"] = "stored"): StoredRecording {
    const recording = this.get(sessionId);
    if (recording?.state !== state)
      throw new Error(`recording ${sessionId} is not ${state} in the library`);
    return recording;
  }

  private change<Result>(run: () => Promise<Result>): Promise<Result> {
    const result = this.lastChange.then(run);
    this.lastChange = result.catch(() => undefined);
    return result;
  }

  private async save(recording: StoredRecording): Promise<StoredRecording> {
    this.manifest.recordings[recording.sessionId] = recording;
    await this.saveManifest();
    return recording;
  }

  private saveManifest(): Promise<void> {
    return this.files.write(
      "library.json",
      utf8Encode(`${JSON.stringify(this.manifest, null, 2)}\n`),
    );
  }

  /** Writes `audio` unless another file is there. */
  private async writeAudio(audio: Uint8Array, path: string): Promise<"done" | "conflict"> {
    const present = await this.files.read(path);
    if (present) return sameBytes(present, audio) ? "done" : "conflict";
    await this.files.write(path, audio);
    return "done";
  }

  private openOriginal(
    original: Uint8Array,
  ): { readonly audio: Uint8Array } | { readonly problem: AudioProblem } {
    let kind: AudioProblem["kind"] = "unsupported";
    try {
      const audio = this.decrypt(original);
      kind = "damaged";
      return { audio: playbackOgg(audio) };
    } catch (error) {
      return { problem: { kind, message: (error as Error).message } };
    }
  }

  /** Why an original gives no playable audio, or null. */
  audioProblem(original: Uint8Array): AudioProblem | null {
    const opened = this.openOriginal(original);
    return "problem" in opened ? opened.problem : null;
  }

  /** Adds an original that is already at `originalPath`. The previous audio stays until new audio replaces it. */
  add(
    sessionId: number,
    original: Uint8Array,
  ): Promise<{ recording: StoredRecording; audioError: string | null }> {
    return this.change(() => this.addNow(sessionId, original));
  }

  private async addNow(
    sessionId: number,
    original: Uint8Array,
  ): Promise<{ recording: StoredRecording; audioError: string | null }> {
    const previous = this.get(sessionId);
    const title = previous?.title ?? null;
    const path = audioPath(sessionId, title, this.layout);
    const file = {
      sessionId,
      size: original.length,
      sha256: sha256(original),
      title,
      state: "stored",
    } as const;
    const opened = this.openOriginal(original);
    let audioError: string | null;
    if ("problem" in opened) {
      audioError = opened.problem.message;
    } else {
      // A failed write leaves the index as it was, so the next sync does not take the new original for complete.
      if (previous?.audio === path) await this.files.write(path, opened.audio);
      if (previous?.audio === path || (await this.writeAudio(opened.audio, path)) === "done") {
        const recording = await this.save({
          ...file,
          seconds: oggDurationSeconds(opened.audio),
          audio: path,
        });
        if (previous?.audio && previous.audio !== path) await this.files.remove(previous.audio);
        return { recording, audioError: null };
      }
      audioError = `${path} already exists`;
    }
    return { recording: await this.save({ ...file, audio: previous?.audio ?? null }), audioError };
  }

  /** The stored original, or null when it is missing or damaged. */
  async intactOriginal(sessionId: number): Promise<Uint8Array | null> {
    const original = await this.files.read(this.originalPath(sessionId));
    return original && sha256(original) === this.get(sessionId)?.sha256 ? original : null;
  }

  /** True when the stored original is intact, has `size` bytes, and still decrypts to the stored audio. */
  async hasVerifiedCopy(sessionId: number, size: number): Promise<boolean> {
    const recording = this.get(sessionId);
    if (recording?.state !== "stored" || recording.size !== size || recording.audio === null)
      return false;
    const original = await this.intactOriginal(sessionId);
    const audio = await this.files.read(recording.audio);
    if (original === null || audio === null) return false;
    try {
      const expected = this.decrypt(original);
      const playable = playbackOgg(expected);
      return sameBytes(audio, playable) || sameBytes(audio, expected);
    } catch {
      return false;
    }
  }

  rename(sessionId: number, title: string): Promise<FileResult> {
    return this.change(async () =>
      this.place({ ...this.stored(sessionId), title: cleanTitle(title) }),
    );
  }

  /** Moves each playable file to its place in `layout` and rebuilds missing ones from the originals. */
  organize(layout: Layout = this.layout): Promise<{ files: FileResult[]; untracked: string[] }> {
    return this.change(() => this.organizeNow(layout));
  }

  private async organizeNow(layout: Layout): Promise<{ files: FileResult[]; untracked: string[] }> {
    this.manifest.layout = layout;
    await this.saveManifest();
    const files: FileResult[] = [];
    for (const recording of this.recordings()) {
      if (recording.state === "stored") files.push(await this.place(recording));
    }
    const tracked = new Set(this.recordings().map((recording) => recording.audio));
    return {
      files,
      untracked: (await this.pruneAudio("audio")).filter((path) => !tracked.has(path)),
    };
  }

  private async place(recording: StoredRecording): Promise<FileResult> {
    const path = audioPath(recording.sessionId, recording.title, this.layout);
    try {
      return await this.placeAt(recording, path);
    } catch (error) {
      return {
        sessionId: recording.sessionId,
        result: "failed",
        path,
        error: (error as Error).message,
      };
    }
  }

  private async placeAt(recording: StoredRecording, path: string): Promise<FileResult> {
    const { sessionId } = recording;
    const current = recording.audio;
    if (current !== null && (await this.exists(current))) {
      if (current === path) return { sessionId, result: "unchanged", path };
      if ((await this.exists(path)) && !(await this.files.isSameFile(current, path)))
        return { sessionId, result: "conflict", path };
      await this.files.move(current, path);
    } else {
      const original = await this.intactOriginal(sessionId);
      if (original === null) return { sessionId, result: "missing", path };
      const opened = this.openOriginal(original);
      if ("problem" in opened) {
        await this.save({ ...recording, audio: null });
        return { sessionId, result: "unplayable", path, error: opened.problem.message };
      }
      if ((await this.writeAudio(opened.audio, path)) === "conflict")
        return { sessionId, result: "conflict", path };
    }
    await this.save({ ...recording, audio: path });
    return { sessionId, result: "done", path };
  }

  /** Lists the files below `folder` and removes empty folders. */
  private async pruneAudio(folder: string): Promise<string[]> {
    const found: string[] = [];
    for (const { name, isFolder } of await this.files.list(folder)) {
      const path = `${folder}/${name}`;
      if (!isFolder) {
        found.push(path);
        continue;
      }
      found.push(...(await this.pruneAudio(path)));
      if ((await this.files.list(path)).length === 0) await this.files.removeEmptyFolder(path);
    }
    return found;
  }

  private async exists(path: string): Promise<boolean> {
    return (await this.files.size(path)) !== null;
  }

  private async moveIfPresent(from: string, to: string): Promise<void> {
    if (await this.exists(from)) await this.files.move(from, to);
  }

  /** Moves the local files to the trash. The device keeps its copy, and sync skips the recording. */
  trash(sessionId: number): Promise<StoredRecording> {
    return this.change(() => this.trashNow(sessionId));
  }

  private async trashNow(sessionId: number): Promise<StoredRecording> {
    const recording = this.stored(sessionId);
    await this.moveIfPresent(this.originalPath(sessionId), this.trashPath(sessionId, "bin"));
    if (recording.audio !== null)
      await this.moveIfPresent(recording.audio, this.trashPath(sessionId, "ogg"));
    return this.save({ ...recording, audio: null, state: "trashed" });
  }

  restore(sessionId: number): Promise<FileResult> {
    return this.change(() => this.restoreNow(sessionId));
  }

  private async restoreNow(sessionId: number): Promise<FileResult> {
    const recording = this.stored(sessionId, "trashed");
    const path = audioPath(sessionId, recording.title, this.layout);
    const trashed = this.trashPath(sessionId, "ogg");
    const hasAudio = await this.exists(trashed);
    if (hasAudio && (await this.exists(path))) return { sessionId, result: "conflict", path };
    await this.moveIfPresent(this.trashPath(sessionId, "bin"), this.originalPath(sessionId));
    await this.moveIfPresent(trashed, path);
    const restored = await this.save({
      ...recording,
      audio: hasAudio ? path : null,
      state: "stored",
    });
    return hasAudio ? { sessionId, result: "done", path } : this.place(restored);
  }

  /** Deletes the files of every trashed recording. This cannot be undone. */
  emptyTrash(sessionIds?: readonly number[]): Promise<number[]> {
    return this.change(() => this.emptyTrashNow(sessionIds));
  }

  private async emptyTrashNow(sessionIds?: readonly number[]): Promise<number[]> {
    const trashed = sessionIds
      ? sessionIds.map((sessionId) => this.stored(sessionId, "trashed"))
      : this.recordings().filter((recording) => recording.state === "trashed");
    for (const recording of trashed) {
      for (const extension of ["bin", "ogg"] as const)
        await this.files.remove(this.trashPath(recording.sessionId, extension));
      await this.save({ ...recording, state: "purged" });
    }
    return trashed.map((recording) => recording.sessionId);
  }

  /** Lets sync download a recording again after the trash was emptied. */
  forgetPurged(sessionId: number): Promise<void> {
    return this.change(() => this.forgetPurgedNow(sessionId));
  }

  private async forgetPurgedNow(sessionId: number): Promise<void> {
    this.stored(sessionId, "purged");
    delete this.manifest.recordings[sessionId];
    await this.saveManifest();
  }
}
