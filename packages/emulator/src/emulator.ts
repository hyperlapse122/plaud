import type { BleConnection } from "@hyperlapse122/plaud-protocol";
import {
  SimulatedNotePro,
  type SimulatedNoteProOptions,
  type SimulatorEvent,
} from "@hyperlapse122/plaud-protocol/simulator";
import {
  CommandError,
  START_FAULTS,
  type StartFault,
  emulatorCommands,
  isEmulatorCommand,
} from "./commands.js";

const MAX_EVENTS = 1000;
/** A Note Pro waits 15 seconds for the account. How long it waits for the answer to event 138 is an assumption. */
const DEVICE_DEADLINES = { handshakeMs: 15_000, answerMs: 10_000 };

export type NoteProEmulatorOptions = Omit<SimulatedNoteProOptions, "onEvent">;

export type EmulatorEventContent =
  | SimulatorEvent
  | { readonly kind: "control"; readonly method: string }
  /** The device could not read a written packet. */
  | { readonly kind: "write_ignored"; readonly length: number }
  /** The MTU was too small for a notification, so the phone got only its beginning. */
  | { readonly kind: "notification_cut"; readonly length: number; readonly sent: number };

/** Ids, lengths and states only. An event has no keys, tokens, account ids or audio. */
export type EmulatorEvent = EmulatorEventContent & {
  /** Counts up from 1. */
  readonly seq: number;
  /** Unix time in milliseconds. */
  readonly time: number;
};

export interface EmulatorStatus {
  readonly name: string;
  readonly bound: boolean;
  /** `open` when the device accepted the account of the phone. */
  readonly connection: "none" | "connected" | "open";
  readonly recording: SimulatedNotePro["recording"];
  readonly battery: { readonly level: number; readonly charging: boolean };
  readonly usbDisk: boolean;
  readonly fault: StartFault | null;
  /** Session ids of the finished recordings, oldest first. */
  readonly recordings: readonly number[];
  readonly lastEvent: number;
}

/** A simulated Note Pro with controls, a status and an event log. */
export class NoteProEmulator {
  private current: SimulatedNotePro;
  private readonly log: EmulatorEvent[] = [];
  private lastEvent = 0;
  private readonly listeners = new Set<(event: EmulatorEvent) => void>();

  constructor(private readonly options: NoteProEmulatorOptions = {}) {
    this.current = this.createDevice();
  }

  /** The device of this moment. `reset` replaces it. */
  get device(): SimulatedNotePro {
    return this.current;
  }

  /** Connects a phone, or returns null while another one is connected. */
  connect(): BleConnection | null {
    return this.current.connection === "none" ? this.current.connect() : null;
  }

  status(): EmulatorStatus {
    const { device } = this;
    const faults = Object.keys(START_FAULTS) as StartFault[];
    return {
      name: device.name,
      bound: device.isBound,
      connection: device.connection,
      recording: device.recording,
      battery: { level: device.batteryLevel, charging: device.charging },
      usbDisk: device.usbDisk,
      fault: faults.find((name) => START_FAULTS[name] === device.startRefusal) ?? null,
      recordings: device.sessionIds,
      lastEvent: this.lastEvent,
    };
  }

  /** The events after `since`. The log keeps the newest 1000. */
  events(since = 0): EmulatorEvent[] {
    return this.log.filter((event) => event.seq > since);
  }

  onEvent(listener: (event: EmulatorEvent) => void): () => void {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  /** Runs a control command by its name. Throws a `CommandError` for a wrong one. */
  execute(method: string, params: unknown = {}): unknown {
    if (!isEmulatorCommand(method)) throw new CommandError("unknown method");
    const result = emulatorCommands[method].execute(this, params);
    this.record({ kind: "control", method });
    return result ?? null;
  }

  /** Drops the phone and goes back to the state at the start. The event log stays. */
  reset(): void {
    this.current.dropLink();
    this.current = this.createDevice();
  }

  /** @internal */
  record(content: EmulatorEventContent): void {
    const event: EmulatorEvent = { ...content, seq: ++this.lastEvent, time: Date.now() };
    this.log.push(event);
    if (this.log.length > MAX_EVENTS) this.log.shift();
    for (const listener of this.listeners) listener(event);
  }

  private createDevice(): SimulatedNotePro {
    return new SimulatedNotePro({
      deadlines: DEVICE_DEADLINES,
      ...this.options,
      onEvent: (event) => this.record(event),
    });
  }
}
