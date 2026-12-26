import type { HostModule } from "../src/host/host";

type Method = (...args: never[]) => unknown;

export class FakeHost implements HostModule {
  readonly files = new Map<string, Uint8Array>();
  readonly secrets = new Map<string, string>();
  readonly appends: number[] = [];
  writeError: string | null = null;

  private readonly methods: Record<string, Method> = {
    size: (path: string) => this.files.get(path)?.length ?? null,
    sync: () => null,
    move: (from: string, to: string) => {
      this.files.set(to, this.files.get(from)!);
      this.files.delete(from);
    },
    remove: (path: string) => void this.files.delete(path),
    list: (path: string) => {
      const names = [...this.files.keys()]
        .filter((file) => file.startsWith(`${path}/`))
        .map((file) => file.slice(path.length + 1).split("/"));
      const entries = new Map(names.map(([name, ...rest]) => [name!, rest.length > 0]));
      return [...entries].map(([name, isFolder]) => ({ name, isFolder }));
    },
    removeEmptyFolder: () => null,
    removeFolder: (path: string) => {
      for (const file of this.files.keys())
        if (file.startsWith(`${path}/`)) this.files.delete(file);
    },
    isSameFile: (a: string, b: string) => a === b,
    getSecret: (name: string) => this.secrets.get(name) ?? null,
    setSecret: (name: string, value: string) => void this.secrets.set(name, value),
    removeSecret: (name: string) => void this.secrets.delete(name),
  };

  call(method: string, args: string, callback: (reply: string) => void): void {
    const run = this.methods[method];
    const values = JSON.parse(args) as never[];
    const reply = run ? { value: run(...values) ?? null } : { error: `Unknown method ${method}` };
    queueMicrotask(() => callback(JSON.stringify(reply)));
  }

  read(path: string, callback: (result: ArrayBuffer | string | null) => void): void {
    const data = this.files.get(path);
    queueMicrotask(() => callback(data ? (data.slice().buffer as ArrayBuffer) : null));
  }

  write(path: string, data: ArrayBuffer, callback: (error: string | null) => void): void {
    if (this.writeError === null) this.files.set(path, new Uint8Array(data.slice(0)));
    queueMicrotask(() => callback(this.writeError));
  }

  append(path: string, data: ArrayBuffer, callback: (error: string | null) => void): void {
    this.appends.push(data.byteLength);
    const before = this.files.get(path) ?? new Uint8Array();
    const joined = new Uint8Array(before.length + data.byteLength);
    joined.set(before);
    joined.set(new Uint8Array(data), before.length);
    this.files.set(path, joined);
    queueMicrotask(() => callback(null));
  }
}
