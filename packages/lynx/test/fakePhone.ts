import type { BleEvent, BluetoothState, PlaudBleModule } from "../src/bridge.js";

type Answer = (args: readonly unknown[]) => unknown;

export class NativeFailure {
  constructor(
    readonly error: string,
    readonly status?: number,
  ) {}
}

/** Behaves like the native module: JSON texts, answers after the call, events by long poll. */
export class FakePhone implements PlaudBleModule {
  state: BluetoothState = "on";
  readonly calls: [method: string, ...args: unknown[]][] = [];
  readonly answers: Record<string, Answer> = {
    requestAccess: () => this.state,
    connect: () => ({ canRequestMtu: true }),
    requestMtu: ([, mtu]) => mtu,
  };
  private events: BleEvent[] = [];
  private waiting: ((reply: string) => void) | null = null;

  call(method: string, args: string, callback: (reply: string) => void): void {
    if (method === "nextEvents") {
      this.waiting = callback;
      this.send();
      return;
    }
    const values = JSON.parse(args) as unknown[];
    this.calls.push([method, ...values]);
    void Promise.resolve(this.answers[method]?.(values)).then((value) => {
      callback(JSON.stringify(value instanceof NativeFailure ? value : { value }));
    });
  }

  emit(event: BleEvent): void {
    this.events.push(event);
    this.send();
  }

  count(method: string): number {
    return this.calls.filter(([name]) => name === method).length;
  }

  /** Number that the last `subscribe` call gave to the native side. */
  get subscription(): number {
    return this.calls.findLast(([name]) => name === "subscribe")?.[4] as number;
  }

  private send(): void {
    if (!this.waiting || this.events.length === 0) return;
    const [callback, value] = [this.waiting, this.events];
    this.waiting = null;
    this.events = [];
    callback(JSON.stringify({ value }));
  }
}
