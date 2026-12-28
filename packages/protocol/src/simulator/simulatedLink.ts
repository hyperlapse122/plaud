import { asciiString, concatBytes, u16, u32, u8, utf8Decode } from "../bytes.js";
import {
  DeviceCommands,
  DevicePush,
  type FilePacket,
  commandOf,
  encodeFilePacket,
  encodeFrame,
  payloadOf,
} from "../commands.js";
import type { BleConnection } from "../gatt.js";
import {
  KeyFrame,
  SessionCipher,
  buildKeyPackets,
  parseKeyPacket,
  sealSessionKeysForSimulator,
} from "../keyExchange.js";
import { pseudoRandom } from "./recordingFile.js";
import type { SimulatedNotePro } from "./simulatedNotePro.js";

const FILE_PACKET_SIZE = 208;
const FILE_PACKETS_PER_TURN = 16;
const GROWTH_CHECK_MS = 50;

type LinkState =
  | {
      readonly kind: "keyExchange";
      readonly signature: Uint8Array[];
      readonly publicKey: Uint8Array[];
    }
  /** `isAccepted` is false until the phone names an account that the device accepts. */
  | {
      readonly kind: "encrypted";
      readonly cipher: SessionCipher;
      readonly publicKeyPem: string;
      isAccepted: boolean;
    }
  | { readonly kind: "closed" };

export interface FileTransfer {
  readonly sessionId: number;
  readonly start: number;
  /** Infinity for a recording that still runs. */
  readonly end: number;
  /** The file up to now. */
  readonly read: () => Uint8Array;
}

/** A timer that does not keep a Node process alive. Returns its cancellation. */
function startTimer(run: () => void, milliseconds: number): () => void {
  const timer = setTimeout(run, milliseconds);
  // Only Node has timers with this method.
  (timer as { unref?: () => void }).unref?.();
  return () => clearTimeout(timer);
}

/** One connection of a phone to the simulated device. */
export class SimulatedLink implements BleConnection {
  private onValue: ((data: Uint8Array) => void) | null = null;
  private onError: ((error: Error) => void) | null = null;
  private state: LinkState = { kind: "keyExchange", signature: [], publicKey: [] };
  private transfer: FileTransfer | null = null;
  private cancelGrowthCheck = (): void => {};
  private cancelDeadline = (): void => {};

  constructor(
    private readonly device: SimulatedNotePro,
    private readonly keySeed: number,
  ) {
    const { handshakeMs } = device.deadlines;
    if (handshakeMs !== undefined)
      this.cancelDeadline = startTimer(
        () => this.drop("the phone named no accepted account in time"),
        handshakeMs,
      );
  }

  get isOpen(): boolean {
    return this.state.kind === "encrypted" && this.state.isAccepted;
  }

  async discover(): Promise<void> {}

  async requestMtu(mtu: number): Promise<number> {
    return mtu;
  }

  async subscribe(
    _service: string,
    _characteristic: string,
    onValue: (data: Uint8Array) => void,
    onError?: (error: Error) => void,
  ): Promise<() => Promise<void>> {
    this.onValue = onValue;
    this.onError = onError ?? null;
    return async () => {
      this.onValue = null;
      this.onError = null;
    };
  }

  async writeCharacteristic(
    _service: string,
    _characteristic: string,
    data: Uint8Array,
  ): Promise<void> {
    const { state } = this;
    if (state.kind === "closed") throw new Error("the link is closed");
    if (state.kind === "keyExchange") this.receiveKeyPacket(state, data);
    else this.receiveFrame(state, state.cipher.open(data));
  }

  async disconnect(): Promise<void> {
    this.close("the phone disconnected");
  }

  drop(reason: string): void {
    if (this.close(reason)) this.onError?.(new Error(reason));
  }

  /** Returns false when the link was closed before. */
  private close(reason: string): boolean {
    if (this.state.kind === "closed") return false;
    this.state = { kind: "closed" };
    this.cancelDeadline();
    this.endTransfer("aborted");
    this.device.linkLost(this, reason);
    return true;
  }

  push(command: number, ...payload: Uint8Array[]): void {
    if (!this.isOpen) return;
    const data = concatBytes(...payload);
    this.device.report({ kind: "push", id: command, length: data.length });
    this.sendFrame(encodeFrame(command, data));
  }

  stopFile(): void {
    if (this.endTransfer("aborted")) this.sendFilePacket({ kind: "end", isComplete: false });
  }

  /** Stops the transfer of a recording that still runs, and leaves another transfer alone. */
  stopGrowingFile(): void {
    if (this.transfer?.end === Infinity) this.stopFile();
  }

  sendFilePacket(packet: FilePacket): void {
    this.sendFrame(encodeFilePacket(packet));
  }

  startFile(transfer: FileTransfer): void {
    this.endTransfer("aborted");
    this.transfer = transfer;
    this.device.report({ kind: "transfer", state: "started", sessionId: transfer.sessionId });
    let offset = transfer.start;
    const sendSome = (): void => {
      if (transfer !== this.transfer) return;
      const file = transfer.read();
      for (let count = 0; count < FILE_PACKETS_PER_TURN && offset < file.length; count++) {
        if (offset >= transfer.end) break;
        const data = file.subarray(
          offset,
          Math.min(offset + FILE_PACKET_SIZE, transfer.end, file.length),
        );
        this.sendFilePacket({ kind: "data", sessionId: transfer.sessionId, offset, data });
        offset += data.length;
        // The phone can stop the transfer or leave while it reads a packet.
        if (transfer !== this.transfer) return;
      }
      if (offset >= transfer.end) {
        this.endTransfer("completed");
        this.sendFilePacket({ kind: "end", isComplete: true });
        this.sendFilePacket({ kind: "done", sessionId: transfer.sessionId });
      } else if (offset < file.length) setTimeout(sendSome, 0);
      else this.cancelGrowthCheck = startTimer(sendSome, GROWTH_CHECK_MS);
    };
    setTimeout(sendSome, 0);
  }

  private endTransfer(state: "completed" | "aborted"): boolean {
    const { transfer } = this;
    if (!transfer) return false;
    this.transfer = null;
    this.cancelGrowthCheck();
    this.device.report({ kind: "transfer", state, sessionId: transfer.sessionId });
    return true;
  }

  private sendFrame(frame: Uint8Array): void {
    if (this.state.kind === "encrypted" && this.state.isAccepted)
      this.onValue?.(this.state.cipher.seal(frame));
  }

  private receiveKeyPacket(
    state: Extract<LinkState, { kind: "keyExchange" }>,
    packet: Uint8Array,
  ): void {
    const { type, total, index, data } = parseKeyPacket(packet);
    const isSignature = type === KeyFrame.SIGNATURE;
    const parts = isSignature ? state.signature : state.publicKey;
    parts[index] = data;
    if (parts.filter(Boolean).length < total) return;
    if (!isSignature) this.sendSessionKeys(utf8Decode(concatBytes(...parts)));
    else if (this.device.knownPublicKeyPem !== null)
      this.sendSessionKeys(this.device.knownPublicKeyPem);
    else this.onValue?.(concatBytes(u16(KeyFrame.SIGNATURE_ACCEPTED), u8(0)));
  }

  private sendSessionKeys(publicKeyPem: string): void {
    const random = pseudoRandom(56, this.keySeed);
    const keys = {
      key: random.slice(0, 32),
      nonce: random.slice(32, 44),
      aad: random.slice(44, 56),
    };
    const envelope = sealSessionKeysForSimulator(keys, publicKeyPem);
    // The phone can answer the last packet at once, so the cipher comes first.
    this.state = {
      kind: "encrypted",
      cipher: new SessionCipher(keys),
      publicKeyPem,
      isAccepted: false,
    };
    for (const packet of buildKeyPackets(KeyFrame.KEYS, envelope)) this.onValue?.(packet);
  }

  private receiveFrame(state: Extract<LinkState, { kind: "encrypted" }>, frame: Uint8Array): void {
    const command = commandOf(frame);
    if (command === null) return;
    const payload = payloadOf(frame);
    this.device.report({ kind: "command", id: command, length: payload.length });
    if (command === DeviceCommands.handshake.request) {
      const accountId = asciiString(payload, 3, payload.length);
      // The device stays silent for a wrong account.
      if (!this.device.acceptPhone(accountId, state.publicKeyPem)) return;
      this.cancelDeadline();
      state.isAccepted = true;
      this.push(command, this.device.handshakeReply());
      this.askForApp();
    } else if (!state.isAccepted) return;
    else if (command === DevicePush.FEATURES) {
      if (payload[0] === 0xff && payload[1] === 8) this.cancelDeadline();
    } else this.device.execute(command, payload);
  }

  private askForApp(): void {
    const { answerMs } = this.device.deadlines;
    if (answerMs !== undefined)
      this.cancelDeadline = startTimer(
        () => this.drop("the phone did not answer the device"),
        answerMs,
      );
    this.push(DevicePush.FEATURES, u32(0x1ff));
  }
}
