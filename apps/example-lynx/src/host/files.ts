import type { LibraryFiles } from "@hyperlapse122/plaud-protocol/library";
import { type HostModule, callHost } from "./host";

/** Joins the bytes of many small Bluetooth packets, because each write crosses into native code. */
const APPEND_BUFFER_BYTES = 64 * 1024;

const exactBuffer = (data: Uint8Array): ArrayBuffer => data.slice().buffer as ArrayBuffer;

const host = (): HostModule => NativeModules.PlaudExample;

const finished = (start: (callback: (error: string | null) => void) => void): Promise<void> =>
  new Promise((resolve, reject) => {
    start((error) => (error ? reject(new Error(error)) : resolve()));
  });

export interface HostFiles extends LibraryFiles {
  /** The same file for the player and the share sheet of the host app. */
  hostPath(path: string): string;
  removeAll(): Promise<void>;
}

/** Keeps a library in a folder of the host app. */
export function hostFiles(root: string): HostFiles {
  const full = (path: string): string => (path === "" ? root : `${root}/${path}`);
  const append = (path: string, data: Uint8Array): Promise<void> =>
    finished((callback) => host().append(full(path), exactBuffer(data), callback));

  return {
    hostPath: full,
    removeAll: () => callHost("removeFolder", root),
    read: (path) =>
      new Promise((resolve, reject) => {
        host().read(full(path), (result) => {
          if (typeof result === "string") reject(new Error(result));
          else resolve(result ? new Uint8Array(result) : null);
        });
      }),
    write: (path, data) =>
      finished((callback) => host().write(full(path), exactBuffer(data), callback)),
    async openAppend(path) {
      let size = (await callHost<number | null>("size", full(path))) ?? 0;
      const buffer = new Uint8Array(APPEND_BUFFER_BYTES);
      let used = 0;
      const flush = async (): Promise<void> => {
        const data = buffer.subarray(0, used);
        used = 0;
        if (data.length > 0) await append(path, data);
      };
      // The library expects the file from now on.
      await append(path, new Uint8Array());
      return {
        get size() {
          return size;
        },
        async append(data) {
          if (used + data.length > buffer.length) await flush();
          if (data.length > buffer.length) await append(path, data);
          else {
            buffer.set(data, used);
            used += data.length;
          }
          size += data.length;
        },
        async close() {
          await flush();
          await callHost("sync", full(path));
        },
      };
    },
    size: (path) => callHost("size", full(path)),
    move: (from, to) => callHost("move", full(from), full(to)),
    remove: (path) => callHost("remove", full(path)),
    list: (path) => callHost("list", full(path)),
    removeEmptyFolder: (path) => callHost("removeEmptyFolder", full(path)),
    isSameFile: (a, b) => callHost("isSameFile", full(a), full(b)),
  };
}
