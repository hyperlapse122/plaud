/** The native module `PlaudBle`, as `NativeModules.PlaudBle` returns it. */
export interface PlaudBleModule {
  /** `args` is a JSON array. The reply is the JSON text of `{ value }` or `{ error, status }`. */
  call(method: string, args: string, callback: (reply: string) => void): void;
}

export type BluetoothState = "on" | "off" | "denied" | "missing";

export type BleEvent =
  | { readonly type: "state"; readonly state: BluetoothState }
  | { readonly type: "scanFailed" }
  /** `data` is the manufacturer data in Base64 and starts with the company id. */
  | { readonly type: "device"; readonly id: string; readonly data: string }
  | { readonly type: "value"; readonly subscription: number; readonly data: string }
  /** Never follows a `disconnect` call. */
  | { readonly type: "disconnected"; readonly id: string; readonly error: string };

interface Reply {
  readonly value?: unknown;
  readonly error?: string;
  readonly status?: number;
}

export class BleError extends Error {
  constructor(
    message: string,
    /** GATT status of Android. */
    readonly status?: number,
  ) {
    super(message);
    this.name = "BleError";
  }
}

/** Turns the calls of the native module into promises and hands out its events. */
export class BleBridge {
  private static readonly all = new WeakMap<PlaudBleModule, BleBridge>();
  private readonly listeners = new Set<(event: BleEvent) => void>();
  private isPumping = false;
  private scans = 0;
  private lastSubscription = 0;

  private constructor(private readonly native: PlaudBleModule) {}

  /** One bridge for each module, because every event is delivered once. */
  static of(native: PlaudBleModule | undefined): BleBridge {
    if (!native)
      throw new Error("The native module PlaudBle is missing. Register it in the host app.");
    let bridge = BleBridge.all.get(native);
    if (!bridge) {
      bridge = new BleBridge(native);
      BleBridge.all.set(native, bridge);
    }
    return bridge;
  }

  call(method: string, ...args: readonly unknown[]): Promise<unknown> {
    return new Promise((resolve, reject) => {
      this.native.call(method, JSON.stringify(args), (text) => {
        const reply = JSON.parse(text) as Reply;
        if (reply.error === undefined) resolve(reply.value);
        else reject(new BleError(reply.error, reply.status));
      });
    });
  }

  listen(listener: (event: BleEvent) => void): () => void {
    this.listeners.add(listener);
    if (!this.isPumping) {
      this.isPumping = true;
      void this.pump();
    }
    return () => this.listeners.delete(listener);
  }

  nextSubscription(): number {
    return ++this.lastSubscription;
  }

  /** The phone has one scan, which several searches can share. */
  async startScan(): Promise<void> {
    this.scans++;
    await this.call("startScan");
  }

  async stopScan(): Promise<void> {
    if (--this.scans === 0) await this.call("stopScan");
  }

  /** The module answers `nextEvents` as soon as it has at least one event. */
  private async pump(): Promise<never> {
    for (;;) {
      const events = (await this.call("nextEvents")) as BleEvent[];
      for (const event of events) this.deliver(event);
    }
  }

  private deliver(event: BleEvent): void {
    // A listener can add another one, which must not get an event from before its time.
    for (const listener of Array.from(this.listeners)) {
      if (!this.listeners.has(listener)) continue;
      try {
        listener(event);
      } catch (error) {
        console.error("a Bluetooth callback of the app failed:", error);
      }
    }
  }
}
