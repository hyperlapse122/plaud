import {
  type BleCentral,
  type BleConnection,
  base64ToBytes,
  bytesToBase64,
} from "@hyperlapse122/plaud-protocol";
import { BleBridge, BleError, type PlaudBleModule } from "./bridge.js";

/** Android reports these statuses when a connection fails for a moment. */
const TRANSIENT_ANDROID_STATUSES: readonly unknown[] = [133, 147, 62];
const CONNECT_ATTEMPTS = 6;
const RETRY_DELAY_MS = 400;
const CONNECT_TIMEOUT_MS = 15_000;

interface Subscription {
  readonly onValue: (data: Uint8Array) => void;
  readonly onError: ((error: Error) => void) | undefined;
  isActive: boolean;
}

class LynxConnection implements BleConnection {
  requestMtu?: (mtu: number) => Promise<number>;
  private readonly subscriptions = new Map<number, Subscription>();
  private readonly stopListening: () => void;
  private lastOperation: Promise<unknown> = Promise.resolve();
  private endedBy: Error | null = null;

  constructor(
    private readonly bridge: BleBridge,
    private readonly id: string,
  ) {
    this.stopListening = bridge.listen((event) => {
      if (event.type === "disconnected" && event.id === id) this.lose(new BleError(event.error));
      if (event.type === "value")
        this.subscriptions.get(event.subscription)?.onValue(base64ToBytes(event.data));
    });
  }

  async open(): Promise<this> {
    try {
      const { canRequestMtu } = (await this.bridge.call(
        "connect",
        this.id,
        CONNECT_TIMEOUT_MS,
      )) as { canRequestMtu: boolean };
      if (canRequestMtu)
        this.requestMtu = async (mtu) => (await this.operate("requestMtu", mtu)) as number;
    } catch (error) {
      this.stopListening();
      throw error;
    }
    return this;
  }

  async discover(): Promise<void> {
    await this.operate("discover");
  }

  async writeCharacteristic(
    serviceUuid: string,
    characteristicUuid: string,
    data: Uint8Array,
  ): Promise<void> {
    await this.operate("write", serviceUuid, characteristicUuid, bytesToBase64(data));
  }

  async subscribe(
    serviceUuid: string,
    characteristicUuid: string,
    onValue: (data: Uint8Array) => void,
    onError?: (error: Error) => void,
  ): Promise<() => Promise<void>> {
    const number = this.bridge.nextSubscription();
    // The first value can arrive before the answer to `subscribe`.
    const subscription: Subscription = { onValue, onError, isActive: false };
    this.subscriptions.set(number, subscription);
    try {
      await this.operate("subscribe", serviceUuid, characteristicUuid, number);
      if (this.endedBy) throw this.endedBy;
    } catch (error) {
      this.subscriptions.delete(number);
      throw error;
    }
    subscription.isActive = true;
    return async () => {
      if (!this.subscriptions.delete(number) || this.endedBy) return;
      await this.operate("unsubscribe", serviceUuid, characteristicUuid);
    };
  }

  async disconnect(): Promise<void> {
    if (this.endedBy) return;
    this.end(new BleError("The connection is closed"));
    await this.bridge.call("disconnect", this.id);
  }

  /** Android accepts one operation at a time. */
  private operate(method: string, ...args: readonly unknown[]): Promise<unknown> {
    const run = (): Promise<unknown> =>
      this.endedBy ? Promise.reject(this.endedBy) : this.bridge.call(method, this.id, ...args);
    const operation = this.lastOperation.then(run, run);
    this.lastOperation = operation;
    return operation;
  }

  private lose(error: Error): void {
    const active = [...this.subscriptions.values()].filter(({ isActive }) => isActive);
    this.end(error);
    for (const { onError } of active) onError?.(error);
  }

  private end(error: Error): void {
    this.endedBy = error;
    this.stopListening();
    this.subscriptions.clear();
  }
}

/** Connects through the native module `PlaudBle`. */
export class LynxBleCentral implements BleCentral {
  private readonly bridge: BleBridge;

  constructor(native: PlaudBleModule | undefined) {
    this.bridge = BleBridge.of(native);
  }

  async connect(deviceId: string): Promise<BleConnection> {
    for (let attempt = 1; ; attempt++) {
      try {
        return await new LynxConnection(this.bridge, deviceId).open();
      } catch (error) {
        const status = error instanceof BleError ? error.status : undefined;
        if (attempt === CONNECT_ATTEMPTS || !TRANSIENT_ANDROID_STATUSES.includes(status))
          throw error;
        await new Promise<void>((resolve) => setTimeout(resolve, RETRY_DELAY_MS));
      }
    }
  }
}
