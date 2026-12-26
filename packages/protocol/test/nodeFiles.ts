import { randomUUID } from "node:crypto";
import { mkdir, open, readFile, readdir, rename, rm, rmdir, stat } from "node:fs/promises";
import { dirname, join } from "node:path";
import type { LibraryFiles } from "../src/library/index.js";

function whenMissing<T>(value: T): (error: NodeJS.ErrnoException) => T {
  return (error) => {
    if (error.code === "ENOENT") return value;
    throw error;
  };
}

export function nodeFiles(root: string): LibraryFiles {
  const at = (path: string): string => join(root, path);
  const prepare = (path: string) => mkdir(dirname(path), { recursive: true, mode: 0o700 });
  return {
    read: (path) => readFile(at(path)).catch(whenMissing(null)),
    async write(path, data) {
      await prepare(at(path));
      const temporary = `${at(path)}.${randomUUID()}.tmp`;
      const file = await open(temporary, "wx", 0o600);
      try {
        await file.writeFile(data);
        await file.sync();
      } finally {
        await file.close();
      }
      await rename(temporary, at(path));
    },
    async openAppend(path) {
      await prepare(at(path));
      const file = await open(at(path), "a", 0o600);
      let { size } = await file.stat();
      return {
        get size() {
          return size;
        },
        async append(data) {
          await file.appendFile(data);
          size += data.length;
        },
        async close() {
          try {
            await file.sync();
          } finally {
            await file.close();
          }
        },
      };
    },
    size: (path) => stat(at(path)).then((info) => info.size, whenMissing(null)),
    async move(from, to) {
      await prepare(at(to));
      await rename(at(from), at(to));
    },
    remove: (path) => rm(at(path), { force: true }),
    list: (folder) =>
      readdir(at(folder), { withFileTypes: true }).then(
        (entries) => entries.map((entry) => ({ name: entry.name, isFolder: entry.isDirectory() })),
        whenMissing([]),
      ),
    removeEmptyFolder: (folder) => rmdir(at(folder)),
    async isSameFile(a, b) {
      const [first, second] = await Promise.all([stat(at(a)), stat(at(b))]);
      return first.ino === second.ino && first.dev === second.dev;
    },
  };
}
