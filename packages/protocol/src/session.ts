import {
  type DeviceCommand,
  DeviceCommands,
  DevicePush,
  type FilePacket,
  type HandshakeInfo,
  type RecordingEntry,
  commandOf,
  encodeFrame,
  eventAnswer,
  featuresAnswer,
  parseFilePacket,
} from "./commands.js";
import { readU16 } from "./bytes.js";
import { type BleConnection, GattUuids } from "./gatt.js";
import {
  KeyFrame,
  SessionCipher,
  buildPublicKeyPackets,
  buildSignaturePackets,
  joinKeyPackets,
  openSessionKeys,
} from "./keyExchange.js";
import type { RecordingChunk, RecordingSource, SourceRecording } from "./library/source.js";

/** What the device needs to accept a phone. All of it can be stored, so later connections need no server. */
export interface NoteProCredentials {
  /** Account id. The device accepts only the account that it is bound to. */
  readonly accountId: string;
  /** Server signature of the serial number, base64. */
  readonly serialSignature: string;
  readonly publicKeyPem: string;
  readonly privateKeyPem: string;
}

/**
 * The device belongs to another account. It refuses by not answering, so a link that breaks at that moment looks the
 * same. Try once more before you tell the person.
 */
export class AccountRejectedError extends Error {
  constructor(options?: ErrorOptions) {
    super("the device did not accept this account", options);
    this.name = "AccountRejectedError";
  }
}

export class DisconnectedError extends Error {
  constructor(reason = "the connection to the device closed") {
    super(reason);
    this.name = "DisconnectedError";
  }
}

export class NoReplyError extends Error {
  constructor(waitingFor: string, timeoutMs: number) {
    super(`the device sent no ${waitingFor} within ${timeoutMs} ms`);
    this.name = "NoReplyError";
  }
}

/** The device stops a transfer when a recording starts or stops, or when USB or Wi-Fi takes over. */
export class TransferAbortedError extends Error {
  constructor() {
    super("the device stopped the transfer");
    this.name = "TransferAbortedError";
  }
}

/** The device gives no recording list while it records. */
export class RecordingActiveError extends Error {
  constructor() {
    super("the device is recording; stop the recording to read the list");
    this.name = "RecordingActiveError";
  }
}

interface TransferSignal {
  readonly aborted: boolean;
  addEventListener(type: "abort", listener: () => void): void;
  removeEventListener(type: "abort", listener: () => void): void;
}

interface Waiter {
  readonly accepts: (packet: Uint8Array) => boolean;
  /** Runs at once, before the next packet arrives. */
  readonly resolve: (packet: Uint8Array) => void;
  readonly reject: (error: Error) => void;
}

const isListPacket = (frame: Uint8Array): boolean =>
  commandOf(frame) === DeviceCommands.listRecordings.response;
const isFilePacket = (frame: Uint8Array): boolean => parseFilePacket(frame) !== null;

/** Packets in arrival order. A packet goes to the oldest waiter that accepts it, or into the backlog. */
class Mailbox {
  private backlog: Uint8Array[] = [];
  private readonly waiters = new Set<Waiter>();
  private closed: Error | null = null;

  constructor(private readonly unclaimed: (packet: Uint8Array) => boolean) {}

  deliver(packet: Uint8Array): void {
    for (const waiter of this.waiters) {
      if (waiter.accepts(packet)) {
        this.waiters.delete(waiter);
        waiter.resolve(packet);
        return;
      }
    }
    if (!this.unclaimed(packet)) this.backlog.push(packet);
  }

  async next(
    accepts: Waiter["accepts"],
    timeoutMs: number,
    waitingFor: string,
    signal?: TransferSignal,
  ): Promise<Uint8Array> {
    if (signal?.aborted) throw new TransferAbortedError();
    const index = this.backlog.findIndex(accepts);
    if (index >= 0) return this.backlog.splice(index, 1)[0]!;
    return this.nextNew(accepts, timeoutMs, waitingFor, {}, signal);
  }

  /** Waits for a packet that arrives after this call. A failed `sent` ends the wait. `onPacket` runs at the arrival. */
  nextNew(
    accepts: Waiter["accepts"],
    timeoutMs: number,
    waitingFor: string,
    { sent, onPacket }: { sent?: () => Promise<void>; onPacket?: () => void } = {},
    signal?: TransferSignal,
  ): Promise<Uint8Array> {
    if (this.closed) return Promise.reject(this.closed);
    return new Promise((resolve, reject) => {
      const fail = (error: unknown): void => {
        signal?.removeEventListener("abort", abort);
        clearTimeout(timer);
        this.waiters.delete(waiter);
        reject(error as Error);
      };
      const timer = setTimeout(() => fail(new NoReplyError(waitingFor, timeoutMs)), timeoutMs);
      const waiter: Waiter = {
        accepts,
        resolve: (packet) => {
          signal?.removeEventListener("abort", abort);
          clearTimeout(timer);
          onPacket?.();
          resolve(packet);
        },
        reject: fail,
      };
      const abort = () => fail(new TransferAbortedError());
      signal?.addEventListener("abort", abort);
      this.waiters.add(waiter);
      sent?.().catch(fail);
    });
  }

  discard(matches: Waiter["accepts"]): void {
    this.backlog = this.backlog.filter((packet) => !matches(packet));
  }

  close(error: Error): void {
    this.closed ??= error;
    for (const waiter of this.waiters) waiter.reject(error);
    this.waiters.clear();
  }
}

/**
 * An encrypted session with a Note Pro. `open` runs the key exchange and the account handshake. The session closes
 * when the link drops; open a new one then.
 */
export class NoteProSession {
  private readonly mailbox = new Mailbox((frame) => this.handlePush(frame));
  private readonly pushListeners = new Set<(frame: Uint8Array) => void>();
  private readonly closeListeners = new Set<(error: Error) => void>();
  private unsubscribe: (() => Promise<void>) | null = null;
  private cipher: SessionCipher | null = null;
  private transfer: Promise<unknown> = Promise.resolve();
  private listing: Promise<unknown> = Promise.resolve();
  private closedWith: Error | null = null;
  private info: HandshakeInfo | null = null;

  private constructor(private readonly connection: BleConnection) {}

  static async open(
    connection: BleConnection,
    credentials: NoteProCredentials,
  ): Promise<NoteProSession> {
    const session = new NoteProSession(connection);
    try {
      await session.start(credentials);
      return session;
    } catch (error) {
      await session.close();
      throw error;
    }
  }

  /** The reply to the handshake: firmware version, time zone and audio format. */
  get handshake(): HandshakeInfo {
    if (!this.info) throw new Error("the session is not open");
    return this.info;
  }

  get isClosed(): boolean {
    return this.closedWith !== null;
  }

  /** Reports frames that answer no request, such as a recording that started on the device. */
  onPush(listener: (frame: Uint8Array) => void): () => void {
    this.pushListeners.add(listener);
    return () => this.pushListeners.delete(listener);
  }

  /** Calls the listener once, also when the link closed before this call. */
  onClose(listener: (error: Error) => void): () => void {
    if (this.closedWith) listener(this.closedWith);
    else this.closeListeners.add(listener);
    return () => this.closeListeners.delete(listener);
  }

  /** Sends a command and parses its reply. */
  async call<Args extends readonly unknown[], Result>(
    command: DeviceCommand<Args, Result>,
    args: Args,
    timeoutMs = 4000,
  ): Promise<Result> {
    return command.parse(await this.request(command, args, timeoutMs));
  }

  /** Sends a command and returns its reply frame. */
  async request<Args extends readonly unknown[]>(
    command: DeviceCommand<Args, unknown>,
    args: Args,
    timeoutMs = 4000,
    onReply?: () => void,
  ): Promise<Uint8Array> {
    const { request, response } = command;
    if (response === null) throw new Error(`command ${request} has no reply; use send`);
    // The reply can arrive before the write returns, so the wait starts first.
    return this.mailbox.nextNew(
      (frame) => commandOf(frame) === response,
      timeoutMs,
      `reply to command ${request}`,
      {
        sent: () => this.send(command, ...args),
        ...(onReply && { onPacket: onReply }),
      },
    );
  }

  async send<Args extends readonly unknown[]>(
    command: DeviceCommand<Args, unknown>,
    ...args: Args
  ): Promise<void> {
    await this.sendFrame(encodeFrame(command.request, command.encode(...args)));
  }

  private async sendFrame(frame: Uint8Array): Promise<void> {
    if (this.closedWith) throw this.closedWith;
    if (!this.cipher) throw new Error("the session is not open");
    // A write on a dropped link fails with the adapter's own error.
    await this.write(this.cipher.seal(frame)).catch((error: unknown) => {
      throw this.closedWith ?? error;
    });
  }

  /** The device names recordings after its clock, which can fall behind after the battery ran out. */
  private async syncTime(): Promise<void> {
    const now = new Date();
    await this.call(DeviceCommands.syncTime, [
      Math.floor(now.getTime() / 1000),
      -now.getTimezoneOffset(),
    ]);
  }

  /**
   * Every finished recording. Lists are read one at a time. The device sends no list while a computer uses it as a
   * disk, which ends in a `NoReplyError`.
   */
  listRecordings(): Promise<RecordingEntry[]> {
    const read = (): Promise<RecordingEntry[]> => this.readList();
    const list = this.listing.then(read, read);
    this.listing = list;
    return list;
  }

  /** The device may split the list over several packets, which do not say to which request they belong. */
  private async readList(): Promise<RecordingEntry[]> {
    const command = DeviceCommands.listRecordings;
    const { sessionId: active } = await this.call(DeviceCommands.getState, []);
    if (active !== 0) throw new RecordingActiveError();
    this.mailbox.discard(isListPacket);
    const entries: RecordingEntry[] = [];
    let list = await this.call(command, [Math.floor(Date.now() / 1000)]);
    while (true) {
      // The device can repeat a packet. Only the one that continues the list counts.
      if (list.index === entries.length) entries.push(...list.entries);
      if (entries.length >= list.total) return entries;
      list = command.parse(await this.mailbox.next(isListPacket, 4000, "recording list"));
    }
  }

  /** Yields the packets of one recording from `startOffset`. Transfers run one at a time. */
  async *readRecording(
    recording: SourceRecording,
    startOffset = 0,
    signal?: TransferSignal,
  ): AsyncGenerator<RecordingChunk> {
    const previous = this.transfer;
    let release = (): void => {};
    this.transfer = new Promise<void>((resolve) => {
      release = resolve;
    });
    await previous;
    try {
      if (signal?.aborted) throw new TransferAbortedError();
      const start = await this.request(
        DeviceCommands.startTransfer,
        [recording.sessionId, startOffset, recording.size],
        5000,
        // The end of an earlier transfer can arrive after its stop reply.
        () => this.mailbox.discard(isFilePacket),
      );
      const { status } = DeviceCommands.startTransfer.parse(start);
      if (status !== 0)
        throw new Error(`the device refused to send the recording: status ${status}`);
      try {
        while (true) {
          const packet = await this.nextFilePacket(signal);
          if (packet?.kind === "done" && packet.sessionId === recording.sessionId) break;
          if (packet?.kind === "end" && !packet.isComplete) throw new TransferAbortedError();
          if (packet?.kind === "data" && packet.sessionId === recording.sessionId) yield packet;
        }
      } finally {
        await this.request(DeviceCommands.stopTransfer, [], 3000).catch(() => undefined);
        // Packets that arrived before the stop would look like the start of the next transfer.
        this.mailbox.discard(isFilePacket);
      }
    } finally {
      release();
    }
  }

  private async nextFilePacket(signal?: TransferSignal): Promise<FilePacket | null> {
    return parseFilePacket(await this.mailbox.next(isFilePacket, 10000, "recording data", signal));
  }

  /** Moves a recording to the trash of the device. */
  async deleteRecording(sessionId: number): Promise<void> {
    const { status } = await this.call(DeviceCommands.deleteRecording, [sessionId]);
    if (status !== 0)
      throw new Error(`the device refused to delete the recording: status ${status}`);
  }

  /** The device as a source for `syncRecordings`. */
  source(): RecordingSource {
    return {
      list: () => this.listRecordings(),
      read: (recording, startOffset) => this.readRecording(recording, startOffset),
      delete: (sessionId) => this.deleteRecording(sessionId),
    };
  }

  async close(): Promise<void> {
    this.finish(new DisconnectedError());
    // No wait: an operation that gets no answer can hold up the unsubscription, and only the disconnect ends it.
    this.unsubscribe?.().catch(() => undefined);
    this.unsubscribe = null;
    await this.connection.disconnect().catch(() => undefined);
  }

  private finish(error: Error): void {
    if (this.closedWith) return;
    this.closedWith = error;
    this.mailbox.close(error);
    for (const listener of this.closeListeners) listener(error);
  }

  private write(data: Uint8Array): Promise<void> {
    return this.connection.writeCharacteristic(GattUuids.service, GattUuids.write, data);
  }

  private async start(credentials: NoteProCredentials): Promise<void> {
    await this.connection.discover();
    await this.connection.requestMtu?.(512);
    this.unsubscribe = await this.connection.subscribe(
      GattUuids.service,
      GattUuids.notify,
      (packet) => this.receive(packet),
      (error) => this.finish(new DisconnectedError(error.message)),
    );
    this.cipher = await this.exchangeKeys(credentials);
    this.info = await this.authenticate(credentials.accountId);
    await this.syncTime();
  }

  /** The device answers the signature with its session keys, or asks for a public key first. */
  private async exchangeKeys(credentials: NoteProCredentials): Promise<SessionCipher> {
    for (const frame of buildSignaturePackets(credentials.serialSignature)) await this.write(frame);
    const isKeyPacket = (packet: Uint8Array) =>
      packet.length >= 4 && readU16(packet, 0) === KeyFrame.KEYS;
    const isAccepted = (packet: Uint8Array) => readU16(packet, 0) === KeyFrame.SIGNATURE_ACCEPTED;
    let first = await this.mailbox.next(
      (packet) => isAccepted(packet) || isKeyPacket(packet),
      3000,
      "answer to the signature",
    );
    if (isAccepted(first)) {
      for (const frame of buildPublicKeyPackets(credentials.publicKeyPem)) await this.write(frame);
      first = await this.mailbox.next(isKeyPacket, 4000, "session key");
    }
    const packets = [first];
    while (packets.length < first[2]!)
      packets.push(await this.mailbox.next(isKeyPacket, 4000, "session key"));
    return new SessionCipher(openSessionKeys(joinKeyPackets(packets), credentials.privateKeyPem));
  }

  private async authenticate(accountId: string): Promise<HandshakeInfo> {
    if (!this.cipher) throw new Error("the key exchange did not finish");
    if (accountId === "") throw new Error("the account id is empty");
    const command = DeviceCommands.handshake;
    const request = this.cipher.seal(encodeFrame(command.request, command.encode(accountId)));
    let writeError: unknown = null;
    const reply = await this.mailbox
      .nextNew((frame) => commandOf(frame) === command.response, 5000, "handshake reply", {
        sent: () =>
          this.write(request).catch((error: unknown) => {
            writeError = error;
            throw error;
          }),
      })
      .catch((error: unknown) => {
        throw this.closedWith ?? writeError ?? new AccountRejectedError({ cause: error });
      });
    const handshake = command.parse(reply);
    if (handshake.status !== 0) throw new AccountRejectedError();
    return handshake;
  }

  private receive(packet: Uint8Array): void {
    if (!this.cipher) {
      this.mailbox.deliver(packet.slice());
      return;
    }
    let frame: Uint8Array;
    try {
      frame = this.cipher.open(packet);
    } catch {
      // A late packet of the key exchange or a replayed one. The device repeats nothing that matters.
      return;
    }
    this.mailbox.deliver(frame);
  }

  /** Takes frames that nobody waits for. Returns false for packets that a later step still needs. */
  private handlePush(frame: Uint8Array): boolean {
    if (!this.cipher || isFilePacket(frame) || isListPacket(frame)) return false;
    const command = commandOf(frame);
    const answer =
      command === DevicePush.FEATURES
        ? featuresAnswer()
        : command === DevicePush.EVENT
          ? eventAnswer(frame)
          : null;
    if (answer) this.sendFrame(answer).catch(() => undefined);
    for (const listener of this.pushListeners) listener(frame);
    return true;
  }
}
