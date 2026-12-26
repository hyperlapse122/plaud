import type { LibraryFiles } from "@hyperlapse122/plaud-protocol/library";
import { Directory, File, FileMode } from "expo-file-system";

const CHUNK_BUFFER_BYTES = 64 * 1024;

/** Joins the bytes of many small Bluetooth packets, because each write crosses into native code. */
class AppendBuffer {
  private readonly bytes = new Uint8Array(CHUNK_BUFFER_BYTES);
  private used = 0;

  constructor(private readonly write: (data: Uint8Array) => Promise<void>) {}

  async add(data: Uint8Array): Promise<void> {
    if (this.used + data.length > this.bytes.length) await this.flush();
    if (data.length > this.bytes.length) return this.write(data);
    this.bytes.set(data, this.used);
    this.used += data.length;
  }

  async flush(): Promise<void> {
    if (this.used === 0) return;
    const data = this.bytes.slice(0, this.used);
    this.used = 0;
    await this.write(data);
  }
}

export interface ExpoFiles extends LibraryFiles {
  /** Address of a file for a player or a share sheet. */
  uri(path: string): string;
}

/** Keeps a library in a folder of expo-file-system, such as `new Directory(Paths.document, "library")`. */
export function expoFiles(root: Directory): ExpoFiles {
  const file = (path: string): File => new File(root, ...path.split("/"));
  const folder = (path: string): Directory =>
    new Directory(root, ...path.split("/").filter(Boolean));
  const makeParent = (path: string): void =>
    file(path).parentDirectory.create({ intermediates: true, idempotent: true });

  /** expo-file-system cannot replace a file in one step. A complete `.new` file without its target ends a broken `write`. */
  async function finishWrite(path: string): Promise<void> {
    const complete = file(`${path}.new`);
    if (!file(path).exists && complete.exists) await complete.move(file(path));
  }

  async function move(from: File, to: File): Promise<void> {
    if (to.exists) to.delete();
    await from.move(to);
  }

  async function isSameFile(a: string, b: string): Promise<boolean> {
    const sameName = (left: string, right: string): boolean =>
      left.normalize("NFC").toLowerCase() === right.normalize("NFC").toLowerCase();
    if (!sameName(a, b)) return false;
    const name = b.slice(b.lastIndexOf("/") + 1);
    const parent = b.includes("/") ? b.slice(0, b.lastIndexOf("/")) : "";
    return (
      folder(parent)
        .list()
        .filter((entry) => sameName(entry.name, name)).length === 1
    );
  }

  return {
    isSameFile,
    uri: (path) => file(path).uri,
    async read(path) {
      await finishWrite(path);
      return file(path).exists ? file(path).bytes() : null;
    },
    async write(path, data) {
      makeParent(path);
      const partial = file(`${path}.partial`);
      if (partial.exists) partial.delete();
      partial.create();
      await partial.write(data);
      await move(partial, file(`${path}.new`));
      await move(file(`${path}.new`), file(path));
    },
    async openAppend(path) {
      makeParent(path);
      if (!file(path).exists) file(path).create();
      let { size } = file(path);
      const handle = file(path).open(FileMode.Append);
      const buffer = new AppendBuffer((data) => handle.writeBytes(data));
      return {
        get size() {
          return size;
        },
        async append(data) {
          await buffer.add(data);
          size += data.length;
        },
        async close() {
          try {
            await buffer.flush();
          } finally {
            handle.close();
          }
        },
      };
    },
    size: async (path) => (file(path).exists ? file(path).size : null),
    async move(from, to) {
      makeParent(to);
      if (await isSameFile(from, to)) {
        // Only the case differs, and to delete the target would delete the file itself.
        const between = file(`${to}.new`);
        await move(file(from), between);
        await between.move(file(to));
      } else await move(file(from), file(to));
    },
    async remove(path) {
      if (file(path).exists) file(path).delete();
    },
    async list(path) {
      if (!folder(path).exists) return [];
      return folder(path)
        .list()
        .map((entry) => ({ name: entry.name, isFolder: entry instanceof Directory }));
    },
    async removeEmptyFolder(path) {
      if (folder(path).list().length === 0) folder(path).delete();
    },
  };
}
