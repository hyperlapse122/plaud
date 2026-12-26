import {
  type DeviceCommand,
  DeviceCommands,
  type NoteProSession,
  Setting,
  commandOf,
  utf8Encode,
} from "@hyperlapse122/plaud-protocol";
import { Problem, type ProblemCode } from "./problem";

export type BatteryMode = "normal" | "lowPower" | "automatic";
export type FindMy = "off" | "pairing" | "paired";

export type Recorder =
  | { readonly phase: "idle" }
  | {
      readonly phase: "recording" | "paused";
      readonly sessionId: number;
      /** Length at `since`, in milliseconds. */
      readonly recordedMs: number;
      /** The length grows from this time on, unless the recorder is paused. */
      readonly since: number;
    };

/** A value is null when the device does not report it. */
export interface DeviceStatus {
  readonly name: string;
  readonly firmware: number;
  readonly battery: { readonly level: number; readonly charging: boolean } | null;
  readonly storage: { readonly freeBytes: number; readonly totalBytes: number } | null;
  readonly batteryMode: BatteryMode | null;
  readonly findMy: FindMy | null;
  readonly beacon: boolean | null;
}

export interface DeviceEvents {
  onStatus(status: DeviceStatus): void;
  onRecorder(recorder: Recorder): void;
  /** A recording was closed and is now in the list. */
  onRecordingSaved(): void;
}

const BATTERY_MODES: readonly BatteryMode[] = ["normal", "lowPower", "automatic"];
const FIND_MY_STATES: readonly FindMy[] = ["off", "pairing", "paired", "paired"];
const FIND_MY_TOKEN_STORED = 1;
const START_FIND_MY = 1;
const MISSING_SETTING = 0xffffffff;
export const MAX_NAME_BYTES = 31;

const START_PROBLEMS: Readonly<Record<number, ProblemCode>> = {
  1: "storageFull",
  2: "usbDisk",
  3: "microphoneFailed",
  4: "recordingActive",
  7: "batteryEmpty",
  8: "updating",
};

export function recordedMs(recorder: Recorder, now: number): number {
  if (recorder.phase === "idle") return 0;
  return (
    recorder.recordedMs + (recorder.phase === "recording" ? Math.max(0, now - recorder.since) : 0)
  );
}

/** The battery modes that a firmware version has. */
export function batteryModes(firmware: number): readonly BatteryMode[] {
  if (firmware >= 66304) return BATTERY_MODES;
  return firmware >= 65792 ? BATTERY_MODES.slice(0, 2) : [];
}

/** Status, settings and recorder of the device while one session is open. */
export class ConnectedDevice {
  private status: DeviceStatus;
  private recorder: Recorder = { phase: "idle" };

  constructor(
    readonly session: NoteProSession,
    name: string,
    private readonly events: DeviceEvents,
  ) {
    this.status = {
      name,
      firmware: session.handshake.versionCode,
      battery: null,
      storage: null,
      batteryMode: null,
      findMy: null,
      beacon: null,
    };
    session.onPush((frame) => this.handlePush(frame));
  }

  get isRecording(): boolean {
    return this.recorder.phase !== "idle";
  }

  get name(): string {
    return this.status.name;
  }

  async refresh(): Promise<void> {
    const state = await this.session.call(DeviceCommands.getState, []);
    this.followSession(state.sessionId);
    await this.refreshBattery();
    const storage = await this.ask(DeviceCommands.getStorage);
    const name = await this.ask(DeviceCommands.getDeviceName);
    const batteryMode = await this.setting(Setting.BATTERY_MODE);
    const findMy =
      state.findMyToken === FIND_MY_TOKEN_STORED ? await this.setting(Setting.FIND_MY) : null;
    const beacon = await this.setting(Setting.BEACON);
    this.update({
      storage,
      name: name || this.status.name,
      batteryMode: batteryMode === null ? null : (BATTERY_MODES[batteryMode] ?? null),
      findMy: findMy === null ? null : (FIND_MY_STATES[findMy] ?? null),
      beacon: beacon === null ? null : beacon !== 0,
    });
  }

  async refreshBattery(): Promise<void> {
    this.update({ battery: await this.ask(DeviceCommands.getBattery) });
  }

  async startRecording(): Promise<void> {
    const { sessionId, status } = await this.session.call(DeviceCommands.startRecording, []);
    if (status !== 0)
      throw new Problem(START_PROBLEMS[status] ?? "unexpected", `start status ${status}`);
    this.follow({ phase: "recording", sessionId, recordedMs: 0, since: Date.now() });
  }

  async pauseRecording(): Promise<void> {
    const { sessionId } = this.active();
    const { status } = await this.session.call(DeviceCommands.pauseRecording, [sessionId]);
    if (status !== 0) throw new Problem("unexpected", `pause status ${status}`);
    this.markPaused(sessionId);
  }

  async resumeRecording(): Promise<void> {
    const { sessionId } = this.active();
    const { status } = await this.session.call(DeviceCommands.resumeRecording, [sessionId]);
    if (status !== 0)
      throw new Problem(START_PROBLEMS[status] ?? "unexpected", `resume status ${status}`);
    this.markResumed(sessionId);
  }

  async stopRecording(): Promise<void> {
    await this.session.call(DeviceCommands.stopRecording, [], 10000);
    this.follow({ phase: "idle" });
    this.events.onRecordingSaved();
  }

  async rename(name: string): Promise<void> {
    if (utf8Encode(name).length > MAX_NAME_BYTES) throw new Problem("nameTooLong");
    this.refuseWhileRecording();
    const applied = await this.session.call(DeviceCommands.setDeviceName, [name]);
    this.update({ name: applied });
    if (applied !== name) throw new Problem("settingNotApplied");
  }

  async setBatteryMode(mode: BatteryMode): Promise<void> {
    this.refuseWhileRecording();
    await this.writeSetting(Setting.BATTERY_MODE, BATTERY_MODES.indexOf(mode));
    this.update({ batteryMode: mode });
  }

  async setBeacon(on: boolean): Promise<void> {
    await this.writeSetting(Setting.BEACON, on ? 1 : 0);
    this.update({ beacon: on });
  }

  /** Makes the device visible to "Add Item" in the Find My app. */
  async startFindMyPairing(): Promise<void> {
    this.refuseWhileRecording();
    await this.writeSetting(Setting.FIND_MY, START_FIND_MY);
    this.update({ findMy: "pairing" });
  }

  /** The device restarts and sends no reply. */
  async resetFindMy(): Promise<void> {
    this.refuseWhileRecording();
    await this.session.send(DeviceCommands.resetFindMy);
  }

  /** Takes effect the next time a cable is connected. The device cannot report the current value. */
  async setUsbDisk(on: boolean): Promise<void> {
    const reply = await this.session.call(DeviceCommands.setUsbDisk, [on]);
    if (reply.on !== on) throw new Problem("settingNotApplied");
  }

  private active(): Exclude<Recorder, { phase: "idle" }> {
    if (this.recorder.phase === "idle") throw new Problem("unexpected", "nothing records");
    return this.recorder;
  }

  private refuseWhileRecording(): void {
    if (this.isRecording) throw new Problem("recordingActive");
  }

  private async setting(type: number): Promise<number | null> {
    const reply = await this.ask(DeviceCommands.readSetting, type);
    return reply?.setting === type && reply.value !== MISSING_SETTING ? reply.value : null;
  }

  private async writeSetting(type: number, value: number): Promise<void> {
    const reply = await this.session.call(DeviceCommands.writeSetting, [type, value]);
    if (reply.setting !== type || reply.value !== value) throw new Problem("settingNotApplied");
  }

  /** Null when the device does not answer. Fails when the link is gone. */
  private async ask<Args extends readonly unknown[], Result>(
    command: DeviceCommand<Args, Result>,
    ...args: Args
  ): Promise<Result | null> {
    try {
      return await this.session.call(command, args);
    } catch (error) {
      if (this.session.isClosed) throw error;
      return null;
    }
  }

  private handlePush(frame: Uint8Array): void {
    switch (commandOf(frame)) {
      case DeviceCommands.getBattery.response:
        return this.update({ battery: DeviceCommands.getBattery.parse(frame) });
      case DeviceCommands.getState.response:
        return this.followSession(DeviceCommands.getState.parse(frame).sessionId);
      case DeviceCommands.startRecording.response: {
        const { sessionId, status } = DeviceCommands.startRecording.parse(frame);
        if (status === 0)
          this.follow({ phase: "recording", sessionId, recordedMs: 0, since: Date.now() });
        return;
      }
      case DeviceCommands.pauseRecording.response: {
        const { sessionId, status } = DeviceCommands.pauseRecording.parse(frame);
        if (status === 0) this.markPaused(sessionId);
        return;
      }
      case DeviceCommands.resumeRecording.response: {
        const { sessionId, status } = DeviceCommands.resumeRecording.parse(frame);
        if (status === 0) this.markResumed(sessionId);
        return;
      }
      case DeviceCommands.stopRecording.response:
        this.follow({ phase: "idle" });
        return this.events.onRecordingSaved();
    }
  }

  /** The state does not tell a pause from a recording. A pause ends with the link, so an unknown recording is running. */
  private followSession(sessionId: number): void {
    if (sessionId === 0) {
      if (this.recorder.phase !== "idle") this.follow({ phase: "idle" });
    } else if (this.recorder.phase === "idle" || this.recorder.sessionId !== sessionId) {
      this.follow({ phase: "recording", sessionId, recordedMs: 0, since: sessionId * 1000 });
    }
  }

  private markPaused(sessionId: number): void {
    if (this.recorder.phase !== "recording") return;
    const now = Date.now();
    this.follow({
      phase: "paused",
      sessionId,
      recordedMs: recordedMs(this.recorder, now),
      since: now,
    });
  }

  private markResumed(sessionId: number): void {
    if (this.recorder.phase !== "paused") return;
    this.follow({
      phase: "recording",
      sessionId,
      recordedMs: this.recorder.recordedMs,
      since: Date.now(),
    });
  }

  private follow(recorder: Recorder): void {
    this.recorder = recorder;
    this.events.onRecorder(recorder);
  }

  private update(change: Partial<DeviceStatus>): void {
    this.status = { ...this.status, ...change };
    this.events.onStatus(this.status);
  }
}
