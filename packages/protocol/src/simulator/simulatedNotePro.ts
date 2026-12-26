import { PROTOCOL_VERSION } from "../advertisement.js";
import { AUDIO_HEADER_SIZE, AUDIO_MAGIC, applyAudioCipher } from "../audio.js";
import { base64ToBytes } from "../base64.js";
import {
  asciiBytes,
  asciiString,
  concatBytes,
  readU16,
  readU32,
  u16,
  u24,
  u32,
  u64,
  u8,
  utf8Decode,
} from "../bytes.js";
import {
  DeviceCommands,
  DevicePush,
  type FilePacket,
  Setting,
  commandOf,
  encodeFilePacket,
  encodeFrame,
  payloadOf,
} from "../commands.js";
import { crc16 } from "../crc.js";
import type { BleConnection } from "../gatt.js";
import {
  KeyFrame,
  SessionCipher,
  buildKeyPackets,
  parseKeyPacket,
  sealSessionKeysForSimulator,
} from "../keyExchange.js";
import { encodeOggOpus } from "../ogg.js";
import { rsaEncryptForSimulator } from "../rsa.js";
import { SAMPLE_PACKETS_BASE64, SAMPLE_PACKET_SIZE } from "./sampleAudio.js";
import { SIMULATED_CREDENTIALS } from "./simulatedCredentials.js";

const PACKETS_PER_SECOND = 50;
const ENTRIES_PER_LIST_PACKET = 7;
const FILE_PACKET_SIZE = 208;
const FILE_PACKETS_PER_TURN = 16;
const SETTING_WRITE = 2;
const STOP_REASON_KEY = 1;
const STOP_REASON_APP = 2;
export interface SimulatedNoteProOptions {
  readonly accountId?: string;
  /** Length in seconds of each recording, oldest first. */
  readonly recordingSeconds?: readonly number[];
  readonly firmwareVersion?: number;
  readonly deviceName?: string;
  readonly batteryLevel?: number;
  readonly now?: () => number;
}

interface ActiveRecording {
  readonly sessionId: number;
  /** Seconds recorded before the last pause. */
  recorded: number;
  /** Null while paused. */
  runningSince: number | null;
}

/** Stands in for the random numbers of the device. The simulator protects nothing. */
function pseudoRandom(length: number, seed: number): Uint8Array {
  let state = (seed * 2654435761) >>> 0 || 1;
  return Uint8Array.from({ length }, () => {
    state ^= state << 13;
    state ^= state >>> 17;
    state = (state ^ (state << 5)) >>> 0;
    return state & 0xff;
  });
}

function sampleAudio(seconds: number): Uint8Array {
  const sample = base64ToBytes(SAMPLE_PACKETS_BASE64);
  const count = sample.length / SAMPLE_PACKET_SIZE;
  const packets = Array.from(
    { length: Math.max(1, Math.round(seconds * PACKETS_PER_SECOND)) },
    (_, index) => {
      const start = (index % count) * SAMPLE_PACKET_SIZE;
      return sample.subarray(start, start + SAMPLE_PACKET_SIZE);
    },
  );
  return encodeOggOpus(packets);
}

/** Wraps audio as a Note Pro does: a 512-byte header with the RSA-wrapped key, then ChaCha20 over the rest. */
function encryptRecording(
  sessionId: number,
  audio: Uint8Array,
  account: string,
  publicKeyPem: string,
): Uint8Array {
  const key = pseudoRandom(32, sessionId);
  const file = new Uint8Array(AUDIO_HEADER_SIZE + audio.length);
  file.set(asciiBytes(AUDIO_MAGIC));
  file.set(concatBytes(u16(1), u16(AUDIO_HEADER_SIZE)), 0x08);
  file.set(asciiBytes(account.slice(0, 32)), 0x10);
  file.set(concatBytes(u16(1), u16(1), u16(1)), 0x30);
  file.set(pseudoRandom(12, sessionId + 1), 0x84);
  file.set(rsaEncryptForSimulator(key, publicKeyPem), 0x100);
  file.set(u32(crc16(file.subarray(0x10, AUDIO_HEADER_SIZE))), 0x0c);
  file.set(audio, AUDIO_HEADER_SIZE);
  // The stream cipher is its own inverse.
  file.set(applyAudioCipher(file, key), AUDIO_HEADER_SIZE);
  return file;
}

/**
 * A Note Pro in memory, with the key exchange, encrypted frames and encrypted recordings. It keeps its state between
 * connections.
 */
export class SimulatedNotePro {
  static readonly credentials = SIMULATED_CREDENTIALS;

  /** The settings that do something. The device answers 0xffffffff for the others. */
  readonly settings = new Map<number, number>([
    [Setting.FIND_MY, 0],
    [Setting.BATTERY_MODE, 0],
    [Setting.BEACON, 0],
  ]);
  /** Recordings by start time. The file is null until a phone has sent its public key. */
  private readonly recordings = new Map<
    number,
    { readonly seconds: number; file: Uint8Array | null }
  >();
  private readonly accountId: string;
  private readonly firmwareVersion: number;
  private readonly now: () => number;
  private publicKeyPem: string = SIMULATED_CREDENTIALS.publicKeyPem;
  private active: ActiveRecording | null = null;
  private link: SimulatedLink | null = null;
  name: string;
  batteryLevel: number;
  /** The device gives no recording list while a computer uses its disk. */
  usbDisk = false;
  /** The device can send a packet of the recording list twice. */
  repeatListPackets = false;

  constructor(options: SimulatedNoteProOptions = {}) {
    this.accountId = (options.accountId ?? SIMULATED_CREDENTIALS.accountId)
      .padEnd(32, "0")
      .slice(0, 32);
    this.firmwareVersion = options.firmwareVersion ?? 67585;
    this.name = options.deviceName ?? "Plaud Note Pro";
    this.batteryLevel = options.batteryLevel ?? 82;
    this.now = options.now ?? Date.now;
    const seconds = options.recordingSeconds ?? [12, 95, 34];
    seconds.forEach((length, index) => {
      const hoursAgo = 3 + (seconds.length - 1 - index) * 26;
      this.recordings.set(Math.floor(this.now() / 1000) - hoursAgo * 3600, {
        seconds: length,
        file: null,
      });
    });
  }

  get sessionIds(): number[] {
    return [...this.recordings.keys()].sort((a, b) => a - b);
  }

  connect(): BleConnection {
    this.link?.drop("another phone connected");
    this.link = new SimulatedLink(this);
    return this.link;
  }

  /** Breaks the link as if the phone went out of range. */
  dropLink(): void {
    this.link?.drop("the device went out of range");
  }

  /** @internal A running recording survives a lost link, but a paused one ends. */
  linkLost(link: BleConnection): void {
    if (this.link !== link) return;
    this.link = null;
    if (this.active?.runningSince === null) this.stopRecording(STOP_REASON_APP);
  }

  /** The record button: starts a recording, or stops the running one. */
  pressRecord(): void {
    if (this.active) this.stopRecording(STOP_REASON_KEY);
    else this.startRecording();
  }

  /** The original file of a recording, as the device stores it. */
  file(sessionId: number): Uint8Array | null {
    const recording = this.recordings.get(sessionId);
    if (!recording) return null;
    recording.file ??= encryptRecording(
      sessionId,
      sampleAudio(recording.seconds),
      this.accountId,
      this.publicKeyPem,
    );
    return recording.file;
  }

  /** @internal */
  acceptPhone(accountId: string, publicKeyPem: string): boolean {
    if (accountId !== this.accountId) return false;
    this.publicKeyPem = publicKeyPem;
    return true;
  }

  /** @internal */
  handshakeReply(): Uint8Array {
    return concatBytes(
      u8(0),
      u16(PROTOCOL_VERSION),
      Uint8Array.of(9, 0, 1, 1, 0, 1),
      asciiBytes("V"),
      u24(this.firmwareVersion),
    );
  }

  /** @internal Answers one command. Unknown commands get no answer, as on the device. */
  execute(command: number, payload: Uint8Array): void {
    const answer = (id: number, ...parts: Uint8Array[]): void => this.link?.push(id, ...parts);
    switch (command) {
      case DeviceCommands.getState.request:
        return answer(command, this.state());
      case DeviceCommands.syncTime.request:
        return answer(command, payload.slice(0, 6));
      case DeviceCommands.getStorage.request:
        return answer(command, u64(62_000_000_000), u64(62_541_529_088), u64(374_788_000));
      case DeviceCommands.readSetting.request: {
        const type = readU16(payload, 1);
        if (payload[0] === SETTING_WRITE && this.settings.has(type))
          this.settings.set(type, readU32(payload, 3));
        return answer(command, u16(type), u32(this.settings.get(type) ?? 0xffffffff));
      }
      case DeviceCommands.getBattery.request:
        return answer(command, u8(0), u8(this.batteryLevel));
      case DeviceCommands.startRecording.request:
        return this.startRecording();
      case DeviceCommands.pauseRecording.request:
        return this.pauseRecording(command, readU32(payload, 0));
      case DeviceCommands.resumeRecording.request:
        return this.resumeRecording(command, readU32(payload, 0));
      case DeviceCommands.stopRecording.request:
        return this.stopRecording(STOP_REASON_APP);
      case DeviceCommands.listRecordings.request:
        return this.sendList(command, payload);
      case DeviceCommands.startTransfer.request:
        return this.sendFile(command, payload);
      case DeviceCommands.stopTransfer.request:
        this.link?.stopFile();
        return answer(DeviceCommands.stopTransfer.response);
      case DeviceCommands.deleteRecording.request: {
        const sessionId = readU32(payload, 0);
        const isActive = this.active?.sessionId === sessionId;
        if (!isActive) this.recordings.delete(sessionId);
        return answer(
          DeviceCommands.deleteRecording.response,
          u32(sessionId),
          u8(isActive ? 1 : 0),
        );
      }
      case DeviceCommands.setDeviceName.request:
        // A rename has no effect while a recording runs. The reply then has the old name.
        if (!this.active) this.name = utf8Decode(payload, 0, payload.indexOf(0));
        return answer(
          DeviceCommands.getDeviceName.request,
          DeviceCommands.setDeviceName.encode(this.name),
        );
      case DeviceCommands.getDeviceName.request:
        return answer(command, DeviceCommands.setDeviceName.encode(this.name));
      case DeviceCommands.setUsbDisk.request:
        return answer(command, payload.slice(0, 1));
      default:
        return undefined;
    }
  }

  /** Sends the end marker of a stopped transfer at any time. */
  pushEndMarker(): void {
    this.link?.sendFilePacket({ kind: "end", isComplete: false });
  }

  private seconds(recording: ActiveRecording): number {
    const running =
      recording.runningSince === null ? 0 : (this.now() - recording.runningSince) / 1000;
    return recording.recorded + running;
  }

  private position(recording: ActiveRecording): number {
    return Math.round(this.seconds(recording) * PACKETS_PER_SECOND) * SAMPLE_PACKET_SIZE;
  }

  private state(): Uint8Array {
    return concatBytes(
      u32(this.active ? 4099 : 1),
      Uint8Array.of(1, 0, 0, 1),
      u32(this.active?.sessionId ?? 0),
      u8(3),
    );
  }

  private startRecording(): void {
    const status = this.usbDisk ? 2 : this.active ? 4 : 0;
    if (status === 0) {
      let sessionId = Math.floor(this.now() / 1000);
      while (this.recordings.has(sessionId)) sessionId++;
      this.active = { sessionId, recorded: 0, runningSince: this.now() };
    }
    this.link?.stopFile();
    this.link?.push(
      DeviceCommands.startRecording.request,
      u32(this.active?.sessionId ?? 0),
      u32(0),
      u8(status),
      u8(1),
    );
  }

  private pauseRecording(command: number, sessionId: number): void {
    const active = this.active;
    let status = 0;
    if (!active) status = 3;
    else if (active.sessionId !== sessionId) status = 2;
    else if (active.runningSince === null) status = 1;
    else {
      active.recorded = this.seconds(active);
      active.runningSince = null;
    }
    this.link?.push(
      command,
      u32(sessionId),
      u32(active ? this.position(active) : 0),
      u8(status),
      u8(1),
    );
  }

  private resumeRecording(command: number, sessionId: number): void {
    const active = this.active;
    const canResume = active?.sessionId === sessionId && active.runningSince === null;
    if (canResume) active.runningSince = this.now();
    this.link?.push(
      command,
      u32(sessionId),
      u32(active ? this.position(active) : 0),
      u8(canResume ? 0 : 6),
      u8(1),
    );
  }

  private stopRecording(reason: number): void {
    const active = this.active;
    this.active = null;
    this.link?.stopFile();
    if (!active)
      return this.link?.push(
        DeviceCommands.stopRecording.request,
        u32(0),
        u8(reason),
        u8(0),
        u32(0),
      );
    this.recordings.set(active.sessionId, { seconds: this.seconds(active), file: null });
    const size = this.file(active.sessionId)?.length ?? 0;
    this.link?.push(
      DeviceCommands.stopRecording.request,
      u32(active.sessionId),
      u8(reason),
      u8(1),
      u32(size),
    );
  }

  private sendList(command: number, payload: Uint8Array): void {
    if (this.active || this.usbDisk) return;
    const since = readU32(payload, 4);
    const ids = this.sessionIds.filter((id) => (payload[8] === 1 ? id === since : id > since));
    for (let index = 0; index === 0 || index < ids.length; index += ENTRIES_PER_LIST_PACKET) {
      const entries = ids
        .slice(index, index + ENTRIES_PER_LIST_PACKET)
        .map((id) => concatBytes(u32(id), u32(this.file(id)?.length ?? 0), Uint8Array.of(0, 1)));
      this.link?.push(command, payload.slice(0, 4), u16(ids.length), u16(index), ...entries);
      if (this.repeatListPackets)
        this.link?.push(command, payload.slice(0, 4), u16(ids.length), u16(index), ...entries);
    }
  }

  private sendFile(command: number, payload: Uint8Array): void {
    const sessionId = readU32(payload, 0);
    const file = this.file(sessionId);
    this.link?.push(command, u32(sessionId), u8(file ? 0 : 2));
    if (file)
      this.link?.startFile(
        sessionId,
        file,
        readU32(payload, 4),
        readU32(payload, 8) || file.length,
      );
  }
}

class SimulatedLink implements BleConnection {
  private onValue: ((data: Uint8Array) => void) | null = null;
  private onError: ((error: Error) => void) | null = null;
  private readonly signature: Uint8Array[] = [];
  private readonly publicKey: Uint8Array[] = [];
  private cipher: SessionCipher | null = null;
  private phoneKeyPem = "";
  private authenticated = false;
  private closed = false;
  private transfer = 0;
  private sending = false;

  constructor(private readonly device: SimulatedNotePro) {}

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
    if (this.closed) throw new Error("the link is closed");
    if (this.cipher) this.receiveFrame(this.cipher.open(data));
    else this.receiveKeyPacket(data);
  }

  async disconnect(): Promise<void> {
    if (this.closed) return;
    this.closed = true;
    this.device.linkLost(this);
  }

  drop(reason: string): void {
    if (this.closed) return;
    this.closed = true;
    this.device.linkLost(this);
    this.onError?.(new Error(reason));
  }

  push(command: number, ...payload: Uint8Array[]): void {
    this.sendFrame(encodeFrame(command, concatBytes(...payload)));
  }

  stopFile(): void {
    if (!this.sending) return;
    this.sending = false;
    this.transfer++;
    this.sendFilePacket({ kind: "end", isComplete: false });
  }

  sendFilePacket(packet: FilePacket): void {
    this.sendFrame(encodeFilePacket(packet));
  }

  startFile(sessionId: number, file: Uint8Array, start: number, end: number): void {
    const transfer = ++this.transfer;
    this.sending = true;
    let offset = start;
    const sendSome = (): void => {
      for (let count = 0; count < FILE_PACKETS_PER_TURN; count++) {
        if (this.closed || transfer !== this.transfer) return;
        if (offset >= end) {
          this.sending = false;
          this.sendFilePacket({ kind: "end", isComplete: true });
          this.sendFilePacket({ kind: "done", sessionId });
          return;
        }
        const data = file.subarray(offset, Math.min(offset + FILE_PACKET_SIZE, end));
        this.sendFilePacket({ kind: "data", sessionId, offset, data });
        offset += data.length;
      }
      setTimeout(sendSome, 0);
    };
    setTimeout(sendSome, 0);
  }

  private notify(data: Uint8Array): void {
    if (!this.closed) this.onValue?.(data);
  }

  private sendFrame(frame: Uint8Array): void {
    if (this.cipher && this.authenticated) this.notify(this.cipher.seal(frame));
  }

  private receiveKeyPacket(packet: Uint8Array): void {
    const { type, total, index, data } = parseKeyPacket(packet);
    const parts = type === KeyFrame.SIGNATURE ? this.signature : this.publicKey;
    parts[index] = data;
    if (parts.filter(Boolean).length < total) return;
    if (type === KeyFrame.SIGNATURE)
      this.notify(concatBytes(u16(KeyFrame.SIGNATURE_ACCEPTED), u8(0)));
    else this.sendSessionKeys(utf8Decode(concatBytes(...parts)));
  }

  private sendSessionKeys(publicKeyPem: string): void {
    const random = pseudoRandom(56, this.device.sessionIds.length + 7);
    const keys = {
      key: random.slice(0, 32),
      nonce: random.slice(32, 44),
      aad: random.slice(44, 56),
    };
    this.phoneKeyPem = publicKeyPem;
    for (const packet of buildKeyPackets(
      KeyFrame.KEYS,
      sealSessionKeysForSimulator(keys, publicKeyPem),
    ))
      this.notify(packet);
    this.cipher = new SessionCipher(keys);
  }

  private receiveFrame(frame: Uint8Array): void {
    const command = commandOf(frame);
    const payload = payloadOf(frame);
    if (command === DeviceCommands.handshake.request) {
      // The device stays silent for a wrong account.
      if (!this.device.acceptPhone(asciiString(payload, 3, payload.length), this.phoneKeyPem))
        return;
      this.authenticated = true;
      this.push(command, this.device.handshakeReply());
      this.push(DevicePush.FEATURES, u32(0x1ff));
      return;
    }
    if (this.authenticated && command !== null) this.device.execute(command, payload);
  }
}
