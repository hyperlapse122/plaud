import type { LibraryFiles } from "../library/files.js";

/** A library folder in memory. */
export function memoryFiles(files = new Map<string, Uint8Array>()): LibraryFiles {
  return {
    read: async (path) => files.get(path) ?? null,
    write: async (path, data) => void files.set(path, data.slice()),
    async openAppend(path) {
      const parts = [files.get(path) ?? new Uint8Array()];
      let size = parts[0]!.length;
      return {
        get size() {
          return size;
        },
        async append(data) {
          parts.push(data.slice());
          size += data.length;
        },
        async close() {
          const all = new Uint8Array(size);
          let offset = 0;
          for (const part of parts) {
            all.set(part, offset);
            offset += part.length;
          }
          files.set(path, all);
        },
      };
    },
    size: async (path) => files.get(path)?.length ?? null,
    async move(from, to) {
      files.set(to, files.get(from)!);
      files.delete(from);
    },
    remove: async (path) => void files.delete(path),
    async list(folder) {
      const names = new Map<string, boolean>();
      for (const path of files.keys()) {
        if (!path.startsWith(`${folder}/`)) continue;
        const [name, ...rest] = path.slice(folder.length + 1).split("/");
        names.set(name!, rest.length > 0);
      }
      return [...names].map(([name, isFolder]) => ({ name, isFolder }));
    },
    removeEmptyFolder: async () => undefined,
    isSameFile: async (a, b) => a === b,
  };
}
