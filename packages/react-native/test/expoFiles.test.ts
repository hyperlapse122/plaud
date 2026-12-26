import type { Directory as ExpoDirectory } from "expo-file-system";
import { beforeEach, expect, test, vi } from "vite-plus/test";
import { expoFiles } from "../src/expoFiles.js";

/** Files by path. `ignoresCase` makes it behave like the disk of a Mac, which the iOS simulator uses. */
const disk = vi.hoisted(() => ({
  ignoresCase: false,
  files: new Map<string, { path: string; data: Uint8Array }>(),
}));

vi.mock("expo-file-system", () => {
  const key = (path: string): string => (disk.ignoresCase ? path.toLowerCase() : path);
  class Entry {
    readonly path: string;
    constructor(root: string | { path: string }, ...parts: string[]) {
      this.path = [typeof root === "string" ? root : root.path, ...parts].join("/");
    }
    get name(): string {
      return this.path.slice(this.path.lastIndexOf("/") + 1);
    }
  }
  class Directory extends Entry {
    create(): void {}
    list(): Entry[] {
      return [...disk.files.values()]
        .filter(({ path }) => path.slice(0, path.lastIndexOf("/")) === this.path)
        .map(({ path }) => new File(path));
    }
  }
  class File extends Entry {
    get exists(): boolean {
      return disk.files.has(key(this.path));
    }
    get parentDirectory(): Directory {
      return new Directory(this.path.slice(0, this.path.lastIndexOf("/")));
    }
    create(): void {
      disk.files.set(key(this.path), { path: this.path, data: new Uint8Array() });
    }
    async write(data: Uint8Array): Promise<void> {
      disk.files.set(key(this.path), { path: this.path, data });
    }
    async bytes(): Promise<Uint8Array> {
      return disk.files.get(key(this.path))!.data;
    }
    delete(): void {
      disk.files.delete(key(this.path));
    }
    async move(to: File): Promise<void> {
      const { data } = disk.files.get(key(this.path))!;
      this.delete();
      await to.write(data);
    }
  }
  return { Directory, File, FileMode: {} };
});

const { Directory } = await import("expo-file-system");
const files = expoFiles(new Directory("library") as ExpoDirectory);
const paths = (): string[] => [...disk.files.values()].map(({ path }) => path);
const content = Uint8Array.of(1, 2, 3);

beforeEach(() => {
  disk.files.clear();
  disk.ignoresCase = false;
});

test.each([true, false])(
  "changes only the case of a name (ignoresCase: %s)",
  async (ignoresCase) => {
    disk.ignoresCase = ignoresCase;
    await files.write("audio/meeting.ogg", content);
    await files.move("audio/meeting.ogg", "audio/Meeting.ogg");
    expect(paths()).toEqual(["library/audio/Meeting.ogg"]);
    expect(await files.read("audio/Meeting.ogg")).toEqual(content);
  },
);

test("a move replaces another file", async () => {
  await files.write("a.ogg", content);
  await files.write("b.ogg", Uint8Array.of(9));
  await files.move("a.ogg", "b.ogg");
  expect(paths()).toEqual(["library/b.ogg"]);
  expect(await files.read("b.ogg")).toEqual(content);
});
