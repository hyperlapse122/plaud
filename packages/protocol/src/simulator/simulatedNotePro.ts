import { PROTOCOL_VERSION, encodeNoteProAdvertisement } from "../advertisement.js";
import {
  asciiBytes,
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
import { DeviceCommands, Setting } from "../commands.js";
import type { BleConnection } from "../gatt.js";
import { GrowingFile, type RecordingOwner, audioSize, recordingFile } from "./recordingFile.js";
import { SIMULATED_CREDENTIALS, SIMULATED_SERIAL } from "./simulatedCredentials.js";
import { SimulatedLink } from "./simulatedLink.js";

const ENTRIES_PER_LIST_PACKET = 7;
const SETTING_WRITE = 2;
const STOP_REASON_KEY = 1;
const STOP_REASON_APP = 2;

/** Why the device refuses to start or resume a recording. */
export const StartRefusal = {
  STORAGE_FULL: 1,
  USB_DISK: 2,
  MICROPHONE: 3,
  BATTERY_EMPTY: 7,
  UPDATING: 8,
} as const;
export type StartRefusal = (typeof StartRefusal)[keyof typeof StartRefusal];

/** When the device leaves a phone that does not do its part. An absent value means never. */
export interface SimulatedDeadlines {
  /** From the connection to an accepted account. A Note Pro waits 15 seconds. */
  readonly handshakeMs?: number;
  /** From event 138 to its answer. The time of a Note Pro is not known. */
  readonly answerMs?: number;
}

/** What happens in the device. It has no keys, account ids or audio. */
export type SimulatorEvent =
  | { readonly kind: "connected" }
  | { readonly kind: "disconnected"; readonly reason: string }
  /** A request of the phone. The length counts the payload. */
  | { readonly kind: "command"; readonly id: number; readonly length: number }
  /** A reply or an event of the device, other than recording data. */
  | { readonly kind: "push"; readonly id: number; readonly length: number }
  | {
      readonly kind: "recording";
      readonly state: "recording" | "paused" | "stopped";
      readonly sessionId: number;
    }
  | {
      readonly kind: "transfer";
      readonly state: "started" | "completed" | "aborted";
      readonly sessionId: number;
    }
  | { readonly kind: "battery"; readonly level: number; readonly charging: boolean };

export interface SimulatedNoteProOptions {
  /** The owner of a bound device. */
  readonly accountId?: string;
  /** False for a device without an owner. The first account that connects becomes its owner. */
  readonly bound?: boolean;
  /** 16 digits. */
  readonly serial?: string;
  /** 881 or 883. */
  readonly projectCode?: number;
  /** The device knows this key from an earlier connection, so it asks no phone for one. */
  readonly knownPublicKeyPem?: string;
  /** Length in seconds of each recording, oldest first. */
  readonly recordingSeconds?: readonly number[];
  readonly firmwareVersion?: number;
  readonly deviceName?: string;
  readonly batteryLevel?: number;
  readonly charging?: boolean;
  /** None by default. */
  readonly deadlines?: SimulatedDeadlines;
  readonly now?: () => number;
  readonly onEvent?: (event: SimulatorEvent) => void;
}

interface ActiveRecording {
  readonly sessionId: number;
  /** Seconds recorded before the last pause. */
  recorded: number;
  /** Null while paused. */
  runningSince: number | null;
  /** The first phone that reads the running recording fixes its key. */
  file: GrowingFile | null;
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
  readonly serial: string;
  /** @internal */
  readonly deadlines: SimulatedDeadlines;
  /** @internal */
  readonly knownPublicKeyPem: string | null;
  private readonly projectCode: number;
  private readonly firmwareVersion: number;
  private readonly now: () => number;
  private readonly onEvent: ((event: SimulatorEvent) => void) | null;
  /** Null for a device without an owner. */
  private accountId: string | null;
  private publicKeyPem: string;
  private active: ActiveRecording | null = null;
  private link: SimulatedLink | null = null;
  private connections = 0;
  private isCharging: boolean;
  name: string;
  /** A change of this value sends nothing. Use `setBattery` for the event. */
  batteryLevel: number;
  /** The device gives no recording list while a computer uses its disk. */
  usbDisk = false;
  /** The device can send a packet of the recording list twice. */
  repeatListPackets = false;
  /** The device refuses to start or resume a recording while this is set. */
  startRefusal: StartRefusal | null = null;

  constructor(options: SimulatedNoteProOptions = {}) {
    this.accountId =
      options.bound === false
        ? null
        : (options.accountId ?? SIMULATED_CREDENTIALS.accountId).padEnd(32, "0").slice(0, 32);
    this.serial = options.serial ?? SIMULATED_SERIAL;
    this.projectCode = options.projectCode ?? 881;
    this.knownPublicKeyPem = options.knownPublicKeyPem ?? null;
    this.publicKeyPem = options.knownPublicKeyPem ?? SIMULATED_CREDENTIALS.publicKeyPem;
    this.deadlines = options.deadlines ?? {};
    this.onEvent = options.onEvent ?? null;
    this.isCharging = options.charging ?? false;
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
    // Rejects a wrong serial number here, and not at the first scan.
    this.advertisement();
  }

  get sessionIds(): number[] {
    return [...this.recordings.keys()].sort((a, b) => a - b);
  }

  /** The recording that runs or is paused. */
  get recording(): {
    readonly sessionId: number;
    readonly state: "recording" | "paused";
    readonly seconds: number;
  } | null {
    const { active } = this;
    return (
      active && {
        sessionId: active.sessionId,
        state: active.runningSince === null ? "paused" : "recording",
        seconds: this.seconds(active),
      }
    );
  }

  get isBound(): boolean {
    return this.accountId !== null;
  }

  get charging(): boolean {
    return this.isCharging;
  }

  /** `open` when the device accepted the account of the phone. */
  get connection(): "none" | "connected" | "open" {
    return this.link === null ? "none" : this.link.isOpen ? "open" : "connected";
  }

  /** The manufacturer data with the company id, or null while a phone is connected. */
  advertisement(): Uint8Array | null {
    if (this.link) return null;
    return encodeNoteProAdvertisement({
      serial: this.serial,
      projectCode: this.projectCode,
      versionCode: this.firmwareVersion,
      protocolVersion: PROTOCOL_VERSION,
      bound: this.isBound,
    });
  }

  connect(): BleConnection {
    this.link?.drop("another phone connected");
    this.link = new SimulatedLink(this, ++this.connections);
    this.report({ kind: "connected" });
    return this.link;
  }

  /** Breaks the link as if the phone went out of range. */
  dropLink(): void {
    this.link?.drop("the device went out of range");
  }

  /** Drops the link and saves an active recording. */
  restart(): void {
    this.link?.drop("the device restarted");
    if (this.active) this.stopRecording(STOP_REASON_KEY);
  }

  /** @internal */
  report(event: SimulatorEvent): void {
    this.onEvent?.(event);
  }

  /** @internal A running recording survives a lost link, but a paused one ends. */
  linkLost(link: BleConnection, reason: string): void {
    if (this.link !== link) return;
    this.link = null;
    this.report({ kind: "disconnected", reason });
    if (this.active?.runningSince === null) this.stopRecording(STOP_REASON_APP);
  }

  /** The record button: starts a recording, or stops the running one. */
  pressRecord(): void {
    if (this.active) this.stopRecording(STOP_REASON_KEY);
    else this.startRecording();
  }

  /** Pauses on the device. Without an active recording nothing happens. */
  pause(): void {
    if (this.active?.runningSince != null)
      this.pauseRecording(DeviceCommands.pauseRecording.request, this.active.sessionId);
  }

  /** Resumes on the device. Without a paused recording nothing happens. */
  resume(): void {
    if (this.active?.runningSince === null)
      this.resumeRecording(DeviceCommands.resumeRecording.request, this.active.sessionId);
  }

  setBattery(level: number): void {
    if (level === this.batteryLevel) return;
    this.batteryLevel = level;
    this.batteryChanged();
  }

  setCharging(charging: boolean): void {
    if (charging === this.isCharging) return;
    this.isCharging = charging;
    this.batteryChanged();
  }

  /** Stores a finished recording and returns its session id. It ends now when no start is given. */
  addRecording(seconds: number, startedAt = Math.floor(this.now() / 1000 - seconds)): number {
    const sessionId = this.freeSessionId(startedAt);
    this.recordings.set(sessionId, { seconds, file: null });
    return sessionId;
  }

  /** The original file of a recording, as the device stores it. */
  file(sessionId: number): Uint8Array | null {
    const recording = this.recordings.get(sessionId);
    if (!recording) return null;
    recording.file ??= recordingFile(sessionId, recording.seconds, this.owner());
    return recording.file;
  }

  /** @internal */
  acceptPhone(accountId: string, publicKeyPem: string): boolean {
    if (accountId !== (this.accountId ??= accountId)) return false;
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
        return this.pushBattery();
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
      case DeviceCommands.resetFindMy.request:
        this.settings.set(Setting.FIND_MY, 0);
        return this.restart();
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
    return audioSize(this.seconds(recording));
  }

  private owner(): RecordingOwner {
    return { accountId: this.accountId ?? "", publicKeyPem: this.publicKeyPem };
  }

  /** Two recordings never have the same id. */
  private freeSessionId(startedAt: number): number {
    let sessionId = startedAt;
    while (this.recordings.has(sessionId) || this.active?.sessionId === sessionId) sessionId++;
    return sessionId;
  }

  private batteryChanged(): void {
    this.report({ kind: "battery", level: this.batteryLevel, charging: this.isCharging });
    this.pushBattery();
  }

  private pushBattery(): void {
    const { batteryLevel: level, isCharging: charging } = this;
    this.link?.push(DeviceCommands.getBattery.response, u8(charging ? 1 : 0), u8(level));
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
    const status = this.usbDisk
      ? StartRefusal.USB_DISK
      : this.active
        ? 4
        : (this.startRefusal ?? 0);
    if (status === 0) {
      const sessionId = this.freeSessionId(Math.floor(this.now() / 1000));
      this.active = { sessionId, recorded: 0, runningSince: this.now(), file: null };
      this.report({ kind: "recording", state: "recording", sessionId });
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
      this.report({ kind: "recording", state: "paused", sessionId });
      this.link?.stopGrowingFile();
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
    const isPaused = active?.sessionId === sessionId && active.runningSince === null;
    const status = isPaused ? (this.startRefusal ?? 0) : 6;
    if (isPaused && status === 0) {
      active.runningSince = this.now();
      this.report({ kind: "recording", state: "recording", sessionId });
    }
    this.link?.push(
      command,
      u32(sessionId),
      u32(active ? this.position(active) : 0),
      u8(status),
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
    const seconds = this.seconds(active);
    this.recordings.set(active.sessionId, {
      seconds,
      file: active.file?.finish(seconds) ?? null,
    });
    this.report({ kind: "recording", state: "stopped", sessionId: active.sessionId });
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
    const start = readU32(payload, 4);
    const end = readU32(payload, 8);
    const active = this.active?.sessionId === sessionId ? this.active : null;
    const file = active ? null : this.file(sessionId);
    this.link?.push(command, u32(sessionId), u8(active || file ? 0 : 2));
    if (active) {
      const growing = (active.file ??= new GrowingFile(sessionId, this.owner()));
      const read = (): Uint8Array => growing.read(this.seconds(active));
      this.link?.startFile({ sessionId, start, end: end || Infinity, read });
    } else if (file)
      this.link?.startFile({
        sessionId,
        start,
        end: Math.min(end || file.length, file.length),
        read: () => file,
      });
  }
}
