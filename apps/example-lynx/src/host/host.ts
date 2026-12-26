/** What the host app tells the page about the phone. It sends the values again after a change. */
export interface PhoneSettings {
  readonly platform: "android" | "ios";
  readonly language: string;
  readonly isDark: boolean;
  readonly reduceMotion: boolean;
  readonly insetTop: number;
  readonly insetBottom: number;
}

/** The native module `PlaudExample` of the host app. Paths are relative to the data folder of the app. */
export interface HostModule {
  /** `args` is a JSON array. The reply is the JSON text of `{ value }` or `{ error }`. */
  call(method: string, args: string, callback: (reply: string) => void): void;
  /** Calls back with the content, null for a missing file, or a message. */
  read(path: string, callback: (result: ArrayBuffer | string | null) => void): void;
  /** Replaces the file in one step. Calls back with null or a message. */
  write(path: string, data: ArrayBuffer, callback: (error: string | null) => void): void;
  append(path: string, data: ArrayBuffer, callback: (error: string | null) => void): void;
}

export async function callHost<Value = void>(
  method: string,
  ...args: readonly unknown[]
): Promise<Value> {
  const text = await new Promise<string>((resolve) =>
    NativeModules.PlaudExample.call(method, JSON.stringify(args), resolve),
  );
  const reply = JSON.parse(text) as { value?: Value; error?: string };
  if (reply.error !== undefined) throw new Error(reply.error);
  return reply.value as Value;
}

export type HostEvent = "back" | "foreground";

export function onHostEvent(name: HostEvent, listener: () => void): () => void {
  const emitter = lynx.getJSModule("GlobalEventEmitter");
  emitter.addListener(name, listener);
  return () => emitter.removeListener(name, listener);
}
