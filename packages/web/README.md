# @hyperlapse122/plaud-web

Control an owner-authorized Plaud Note Pro from a browser, download Ogg/Opus recordings and listen while the recorder is running. This unofficial package targets protocol version 20. The hardware test used Chrome on macOS.

## Setup

Configure [GitHub Packages](https://github.com/hyperlapse122/plaud#install) for the scope and install the released package with `pnpm add @hyperlapse122/plaud-web`. For a local checkout, run `pnpm build:packages` from the repository root and import the SDK from `packages/web/dist/index.js`.

Serve your app over HTTPS or localhost. Check [Web Bluetooth support](https://developer.mozilla.org/en-US/docs/Web/API/Web_Bluetooth_API#browser_compatibility). Close other clients before connecting. Only select your own recorder. The chooser can show unrelated devices because the recorder may omit its service UUID from advertisements.

Provide the owner's `NoteProCredentials` through a trusted application flow. These include the account ID, device signature and key pair. See [account setup](https://github.com/hyperlapse122/plaud/blob/main/docs/account.md). Keep credentials out of client bundles, analytics, URLs and logs. Only run trusted scripts on the page that handles the private key. The package includes no account server or persistent credential store.

## Connect and record

Call this function directly from a click handler with credentials already available.

```ts
import {
  connectNotePro,
  supportsWebBluetooth,
  type NoteProCredentials,
} from "@hyperlapse122/plaud-web";

export async function connect(credentials: NoteProCredentials) {
  if (!supportsWebBluetooth()) throw new Error("Web Bluetooth unavailable");
  const recorder = await connectNotePro(credentials);
  recorder.session.onClose(() => console.info("Recorder disconnected"));
  return recorder;
}
```

Opening a session synchronizes the recorder clock. Use `requestNotePro()` followed by `WebNotePro.open(connection, credentials)` to separate the chooser from authentication. On disconnect, open a new session. The recorder can keep recording after a lost connection.

Await each operation before issuing the next one. Bind each action to its own control. Keep the ID returned by `start()` so that a change of recording can be detected before a control command.

```ts
const id = await recorder.start();
// Later, from separate controls
await recorder.pause(id);
await recorder.resume(id);
await recorder.stop(id);
const item = (await recorder.listRecordings()).find((entry) => entry.sessionId === id);
if (item) {
  const url = URL.createObjectURL(await recorder.download(item));
  audio.src = url;
  // Call URL.revokeObjectURL(url) when the player releases the file.
}
await recorder.close();
```

`state()` returns a session ID of zero when idle. The device reports the same ID when paused. `battery()` returns the level and charging flag. `download(entry, signal?)` assembles a decrypted playback Blob in memory. Use `recorder.session.readRecording(entry)` to stream the original file to storage for large recordings. An aborted download rejects with `TransferAbortedError`.

## Monitor the current recording

Wear headphones. Call this function from a user gesture after starting a recording. Keep the returned stop function and await it before pausing or stopping the recording.

```ts
import type { WebNotePro } from "@hyperlapse122/plaud-web";

export function listen(recorder: WebNotePro, id: number) {
  const context = new AudioContext();
  const controller = new AbortController();
  const done = recorder
    .monitor(id, context, controller.signal, ({ stage, seconds }) => {
      console.info(stage, seconds);
    })
    .finally(() => context.close());
  return { done, stopListening: () => controller.abort() };
}
```

Handle errors from `done` immediately. Call `stopListening()`, await `done`, then call `recorder.stop(id)` to end the recording. Cancelling the monitor leaves the recorder running. Use `for await (const ogg of recorder.live(id, signal))` for custom processing. Each chunk is a self-contained Ogg file. Consume batches promptly. Only one file transfer runs per session.

Monitoring starts at the beginning of the growing file. Firmware buffering and decoding introduce delay. Reopening a monitor replays earlier audio. Pausing or a physical button press can interrupt the transfer. Download the finished file for the complete recording. Continuous background operation and long sessions have not been verified.
