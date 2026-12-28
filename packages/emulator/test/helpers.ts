import {
  type BleConnection,
  type NearbyDevice,
  NoteProSession,
  type Radio,
} from "@hyperlapse122/plaud-protocol";
import type { RunningEmulator } from "../src/index.js";

/** Scans until the first device, as an app does. */
export function findDevice(radio: Radio): Promise<NearbyDevice> {
  return new Promise((resolve, reject) => {
    const stop = radio.scan(
      (device) => {
        // The scan can report before it returns its end.
        queueMicrotask(() => stop());
        resolve(device);
      },
      (problem) => {
        stop();
        reject(new Error(problem));
      },
    );
  });
}

export const connect = async (running: RunningEmulator): Promise<BleConnection> =>
  (await findDevice(running.radio())).connect();

export const openSession = async (running: RunningEmulator): Promise<NoteProSession> =>
  NoteProSession.open(await connect(running), running.credentials);

export async function until(condition: () => boolean): Promise<void> {
  const limit = Date.now() + 5000;
  while (!condition()) {
    if (Date.now() > limit) throw new Error("the condition did not come true");
    await new Promise((resolve) => setTimeout(resolve, 5));
  }
}

export const call = (
  { httpUrl, token }: Pick<RunningEmulator, "httpUrl" | "token">,
  method: string,
  params?: unknown,
): Promise<Response> =>
  fetch(`${httpUrl}/api/command`, {
    method: "POST",
    headers: { authorization: `Bearer ${token}` },
    body: JSON.stringify({ method, params }),
  });

/** A WebSocket client without the package, for messages that `createEmulatorRadio` never sends. */
export async function rawClient({ url, token }: RunningEmulator) {
  const socket = new WebSocket(`${url}?token=${token}`);
  const messages: Record<string, unknown>[] = [];
  socket.addEventListener("message", ({ data }) => messages.push(JSON.parse(String(data))));
  let isClosed = false;
  socket.addEventListener("close", () => (isClosed = true));
  await new Promise((resolve, reject) => {
    socket.addEventListener("open", resolve);
    socket.addEventListener("error", reject);
  });
  return {
    messages,
    isClosed: () => isClosed,
    close: () => socket.close(),
    send: (text: string) => socket.send(text),
    async request(message: Record<string, unknown> & { requestId: number }) {
      socket.send(JSON.stringify(message));
      const answer = () => messages.find((each) => each.requestId === message.requestId);
      await until(() => answer() !== undefined);
      return answer()!;
    },
  };
}
