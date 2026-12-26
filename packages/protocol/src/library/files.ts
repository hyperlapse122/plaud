export interface AppendHandle {
  /** Bytes in the file, including what this handle added. */
  readonly size: number;
  append(data: Uint8Array): Promise<void>;
  /** Returns when the data is on the disk. */
  close(): Promise<void>;
}

/** File access for one library folder. Paths are relative to it and use `/`. Writers create missing folders. */
export interface LibraryFiles {
  read(path: string): Promise<Uint8Array | null>;
  /** Replaces the file in one step, so that a crash never leaves half of it. */
  write(path: string, data: Uint8Array): Promise<void>;
  openAppend(path: string): Promise<AppendHandle>;
  /** Null when there is no such file. */
  size(path: string): Promise<number | null>;
  /** Replaces a file that is already at `to`. */
  move(from: string, to: string): Promise<void>;
  /** Does nothing when the file is missing. */
  remove(path: string): Promise<void>;
  /** Empty when the folder is missing. */
  list(folder: string): Promise<readonly { readonly name: string; readonly isFolder: boolean }[]>;
  removeEmptyFolder(folder: string): Promise<void>;
  /** True for one file under two names, such as a change of case on macOS and iOS. */
  isSameFile(a: string, b: string): Promise<boolean>;
}

export function sameBytes(a: Uint8Array, b: Uint8Array): boolean {
  return a.length === b.length && a.every((byte, index) => byte === b[index]);
}
