import {
  type BleConnection,
  PROTOCOL_VERSION,
  type Radio,
  readNoteProAdvertisement,
} from "@hyperlapse122/plaud-protocol";
import {
  type ClientMessage,
  type ResponseMessage,
  type ServerMessage,
  type WireErrorCode,
  encodeMessage,
  parseServerMessage,
} from "./wire.js";

const OPEN_TIMEOUT_MS = 5000;
const REQUEST_TIMEOUT_MS = 10_000;
const SCAN_RETRY_MS = 1000;

export interface EmulatorRadioOptions {
  /** The WebSocket address, for example `ws://127.0.0.1:47821/gatt`. */
  readonly url: string;
  readonly token: string;
}

/** The emulator refused a request. */
export class EmulatorError extends Error {
  constructor(
    readonly code: WireErrorCode,
    message: string,
  ) {
    super(message);
    this.name = "EmulatorError";
  }
}

type WithoutId<Message> = Message extends unknown ? Omit<Message, "requestId"> : never;
type Request = WithoutId<ClientMessage>;
type ResponseTo<Command> = Extract<ResponseMessage, { command: Command }>;

interface PendingRequest {
  readonly resolve: (response: ResponseMessage) => void;
  readonly reject: (error: Error) => void;
  readonly timer: ReturnType<typeof setTimeout>;
}

interface SocketUser {
  readonly onMessage: (message: ServerMessage) => void;
  readonly onLost: (error: Error) => void;
}

/** One WebSocket from its opening to its end. */
class EmulatorSocket {
  private readonly socket: WebSocket;
  private readonly openTimer: ReturnType<typeof setTimeout>;
  /** Null once the socket is open. */
  private unsent: string[] | null = [];
  private readonly pending = new Map<number, PendingRequest>();
  private lastRequestId = 0;
  private closedWith: Error | null = null;

  constructor(
    address: string,
    private readonly events: {
      readonly isNeeded: () => boolean;
      readonly onMessage: (message: ServerMessage) => void;
      readonly onClose: (error: Error) => void;
    },
  ) {
    this.socket = new WebSocket(address);
    const unreachable = (): void => this.close(new Error("the emulator is not reachable"));
    this.openTimer = setTimeout(unreachable, OPEN_TIMEOUT_MS);
    this.socket.addEventListener("open", () => {
      clearTimeout(this.openTimer);
      const unsent = this.unsent ?? [];
      this.unsent = null;
      for (const text of unsent) this.socket.send(text);
    });
    this.socket.addEventListener("error", unreachable);
    this.socket.addEventListener("close", () =>
      this.close(new Error("the connection to the emulator closed")),
    );
    this.socket.addEventListener("message", ({ data }: MessageEvent<unknown>) => {
      const parsed = typeof data === "string" ? parseServerMessage(data) : null;
      if (parsed?.ok) this.receive(parsed.message);
      else this.close(new Error("the emulator sent a message that this client does not know"));
    });
  }

  /** `onReply` runs before the next message arrives. */
  request<Command extends Request["type"]>(
    request: Extract<Request, { type: Command }>,
    onReply?: (response: ResponseTo<Command>) => void,
  ): Promise<ResponseTo<Command>> {
    if (this.closedWith) return Promise.reject(this.closedWith);
    const requestId = ++this.lastRequestId;
    return new Promise((resolve, reject) => {
      const timer = setTimeout(
        () => this.close(new Error("the emulator does not answer")),
        REQUEST_TIMEOUT_MS,
      );
      this.pending.set(requestId, {
        timer,
        reject,
        resolve: (response) => {
          if (response.command !== request.type)
            return reject(new Error("the emulator answered another command"));
          const matching = response as ResponseTo<Command>;
          onReply?.(matching);
          resolve(matching);
        },
      });
      const text = encodeMessage({ ...request, requestId } as ClientMessage);
      if (this.unsent) this.unsent.push(text);
      else this.socket.send(text);
    });
  }

  closeWhenIdle(): void {
    if (this.pending.size === 0 && !this.events.isNeeded())
      this.close(new Error("the connection to the emulator is not in use"));
  }

  private receive(message: ServerMessage): void {
    if (this.closedWith) return;
    if (message.type !== "response" && message.type !== "error")
      return this.events.onMessage(message);
    const { requestId } = message;
    const pending = requestId === null ? undefined : this.pending.get(requestId);
    if (!pending || requestId === null) return;
    this.pending.delete(requestId);
    clearTimeout(pending.timer);
    if (message.type === "response") pending.resolve(message);
    else pending.reject(new EmulatorError(message.code, message.message));
    this.closeWhenIdle();
  }

  private close(error: Error): void {
    if (this.closedWith) return;
    this.closedWith = error;
    clearTimeout(this.openTimer);
    this.socket.close();
    for (const { reject, timer } of this.pending.values()) {
      clearTimeout(timer);
      reject(error);
    }
    this.pending.clear();
    this.events.onClose(error);
  }
}

/** The socket that all scans and connections of a radio share. It opens for the first user and closes after the last. */
class SharedSocket {
  private current: EmulatorSocket | null = null;
  private readonly users = new Set<SocketUser>();

  constructor(private readonly address: string) {}

  open(user: SocketUser): EmulatorSocket {
    this.users.add(user);
    return (this.current ??= new EmulatorSocket(this.address, {
      isNeeded: () => this.users.size > 0,
      onMessage: (message) => {
        for (const each of this.users) each.onMessage(message);
      },
      onClose: (error) => {
        this.current = null;
        const users = [...this.users];
        this.users.clear();
        for (const each of users) each.onLost(error);
      },
    }));
  }

  release(user: SocketUser): void {
    if (this.users.delete(user)) this.current?.closeWhenIdle();
  }
}

interface Subscription {
  readonly service: string;
  readonly characteristic: string;
  readonly onValue: (data: Uint8Array) => void;
  readonly onError: ((error: Error) => void) | undefined;
}

class EmulatorConnection implements BleConnection {
  private readonly subscriptions = new Set<Subscription>();
  private readonly socket: EmulatorSocket;
  private readonly user: SocketUser = {
    onMessage: (message) => this.receive(message),
    onLost: (error) => this.lose(error),
  };
  private connectionId = "";
  private closedWith: Error | null = null;

  private constructor(private readonly shared: SharedSocket) {
    this.socket = shared.open(this.user);
  }

  static async open(shared: SharedSocket, deviceId: string): Promise<EmulatorConnection> {
    const connection = new EmulatorConnection(shared);
    try {
      await connection.socket.request({ type: "connect", deviceId }, (response) => {
        connection.connectionId = response.connectionId;
      });
    } catch (error) {
      shared.release(connection.user);
      throw error;
    }
    return connection;
  }

  async discover(): Promise<void> {
    if (this.closedWith) throw this.closedWith;
  }

  async requestMtu(mtu: number): Promise<number> {
    return (await this.request({ type: "request_mtu", connectionId: this.connectionId, mtu })).mtu;
  }

  async writeCharacteristic(
    service: string,
    characteristic: string,
    data: Uint8Array,
  ): Promise<void> {
    const { connectionId } = this;
    await this.request({ type: "write", connectionId, service, characteristic, data });
  }

  async subscribe(
    service: string,
    characteristic: string,
    onValue: (data: Uint8Array) => void,
    onError?: (error: Error) => void,
  ): Promise<() => Promise<void>> {
    const { connectionId } = this;
    const target = { type: "subscribe", connectionId, service, characteristic } as const;
    const subscription = { service, characteristic, onValue, onError };
    // The first notification can follow the response at once.
    this.subscriptions.add(subscription);
    try {
      await this.request({ ...target, enable: true });
    } catch (error) {
      this.subscriptions.delete(subscription);
      throw error;
    }
    return async () => {
      this.subscriptions.delete(subscription);
      if (!this.closedWith) await this.request({ ...target, enable: false });
    };
  }

  async disconnect(): Promise<void> {
    if (this.closedWith) return;
    this.closedWith = new Error("the connection is closed");
    this.subscriptions.clear();
    const { connectionId } = this;
    // A socket that closes at this moment ends the connection too.
    const done = this.socket.request({ type: "disconnect", connectionId }).catch(() => undefined);
    this.shared.release(this.user);
    await done;
  }

  private request<Command extends Request["type"]>(
    request: Extract<Request, { type: Command }>,
  ): Promise<ResponseTo<Command>> {
    return this.closedWith
      ? Promise.reject(this.closedWith)
      : this.socket.request<Command>(request);
  }

  private receive(message: ServerMessage): void {
    if (message.type === "disconnected" && message.connectionId === this.connectionId)
      this.lose(new Error(message.reason));
    else if (message.type === "notification" && message.connectionId === this.connectionId) {
      for (const { service, characteristic, onValue } of this.subscriptions)
        if (
          service.toLowerCase() === message.service &&
          characteristic.toLowerCase() === message.characteristic
        )
          onValue(message.data);
    }
  }

  private lose(error: Error): void {
    if (this.closedWith) return;
    this.closedWith = error;
    this.shared.release(this.user);
    const subscriptions = [...this.subscriptions];
    this.subscriptions.clear();
    for (const { onError } of subscriptions) onError?.(error);
  }
}

/**
 * A `Radio` that reaches a running emulator instead of Bluetooth. It needs a global `WebSocket`, which React Native,
 * browsers and Node 22 have.
 */
export function createEmulatorRadio({ url, token }: EmulatorRadioOptions): Radio {
  const shared = new SharedSocket(
    `${url}${url.includes("?") ? "&" : "?"}token=${encodeURIComponent(token)}`,
  );
  const scans = new Set<SocketUser>();

  return {
    scan(onDevice, onProblem) {
      const seen = new Set<string>();
      let isStopped = false;
      let isProblemKnown = false;
      let retry: ReturnType<typeof setTimeout> | undefined;

      const user: SocketUser = {
        onMessage(message) {
          if (message.type !== "advertisement") return;
          const { deviceId, manufacturerData } = message;
          const data = readNoteProAdvertisement(manufacturerData);
          if (data?.protocolVersion !== PROTOCOL_VERSION) return;
          const { serial, versionCode, bound } = data;
          const key = JSON.stringify([deviceId, serial, versionCode, bound]);
          if (seen.has(key)) return;
          seen.add(key);
          onDevice({
            id: deviceId,
            serial,
            versionCode,
            bound,
            connect: () => EmulatorConnection.open(shared, deviceId),
          });
        },
        onLost() {
          if (isStopped) return;
          // Like Bluetooth that is off: the scan goes on when the emulator is back.
          retry = setTimeout(start, SCAN_RETRY_MS);
          if (isProblemKnown) return;
          isProblemKnown = true;
          onProblem("bluetoothOff");
        },
      };
      let socket: EmulatorSocket;
      const start = (): void => {
        socket = shared.open(user);
        socket.request({ type: "scan_start" }).then(
          () => (isProblemKnown = false),
          () => undefined,
        );
      };
      scans.add(user);
      start();

      return () => {
        if (isStopped) return;
        isStopped = true;
        clearTimeout(retry);
        scans.delete(user);
        if (scans.size === 0) socket.request({ type: "scan_stop" }).catch(() => undefined);
        shared.release(user);
      };
    },
  };
}
