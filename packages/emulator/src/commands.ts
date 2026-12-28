import { StartRefusal } from "@hyperlapse122/plaud-protocol/simulator";
import type { NoteProEmulator } from "./emulator.js";

/** A control command that does not exist, has wrong parameters or does not fit the state of the device. */
export class CommandError extends Error {
  constructor(message: string) {
    super(message);
    this.name = "CommandError";
  }
}

/** Reasons to refuse a recording, by the name that `set_fault` takes. */
export const START_FAULTS = {
  storage_full: StartRefusal.STORAGE_FULL,
  usb_disk: StartRefusal.USB_DISK,
  microphone: StartRefusal.MICROPHONE,
  battery_empty: StartRefusal.BATTERY_EMPTY,
  updating: StartRefusal.UPDATING,
} as const;
export type StartFault = keyof typeof START_FAULTS;
const isStartFault = (value: unknown): value is StartFault =>
  typeof value === "string" && Object.hasOwn(START_FAULTS, value);

type Parser<Value> = (value: unknown, name: string) => Value;

const integer =
  (minimum: number, maximum: number): Parser<number> =>
  (value, name) => {
    if (typeof value !== "number" || !Number.isInteger(value) || value < minimum || value > maximum)
      throw new CommandError(`${name} must be an integer from ${minimum} to ${maximum}`);
    return value;
  };
const flag: Parser<boolean> = (value, name) => {
  if (typeof value !== "boolean") throw new CommandError(`${name} must be true or false`);
  return value;
};
const fault: Parser<StartFault | null> = (value, name) => {
  if (value !== null && !isStartFault(value))
    throw new CommandError(
      `${name} must be null or one of ${Object.keys(START_FAULTS).join(", ")}`,
    );
  return value;
};
const optional =
  <Value>(parser: Parser<Value>): Parser<Value | undefined> =>
  (value, name) =>
    value === undefined ? undefined : parser(value, name);

export const batteryLevel = integer(0, 100);
/** A day. The device makes the audio of a recording at once in memory. */
export const recordingSeconds = integer(1, 24 * 3600);

type Shape = Readonly<Record<string, Parser<unknown>>>;
type Params<Fields extends Shape> = { readonly [Name in keyof Fields]: ReturnType<Fields[Name]> };

interface EmulatorCommand {
  readonly description: string;
  readonly execute: (emulator: NoteProEmulator, params: unknown) => unknown;
}

function command<Fields extends Shape>(
  description: string,
  shape: Fields,
  run: (emulator: NoteProEmulator, params: Params<Fields>) => unknown,
): EmulatorCommand {
  return {
    description,
    execute(emulator, params) {
      if (typeof params !== "object" || params === null || Array.isArray(params))
        throw new CommandError("params must be an object");
      const values: Record<string, unknown> = { ...params };
      const unknownName = Object.keys(values).find((name) => !Object.hasOwn(shape, name));
      if (unknownName !== undefined) throw new CommandError(`unknown parameter ${unknownName}`);
      const parsed = Object.fromEntries(
        Object.entries(shape).map(([name, parser]) => [name, parser(values[name], name)]),
      );
      return run(emulator, parsed as Params<Fields>);
    },
  };
}

/** Everything that a person or the surroundings can do to the device. */
export const emulatorCommands = {
  press_record: command("Press the record button: start, or stop the active recording", {}, (e) =>
    e.device.pressRecord(),
  ),
  pause: command("Pause the running recording on the device", {}, (e) => {
    if (e.device.recording?.state !== "recording")
      throw new CommandError("no recording is running");
    e.device.pause();
  }),
  resume: command("Resume the paused recording on the device", {}, (e) => {
    if (e.device.recording?.state !== "paused") throw new CommandError("no recording is paused");
    e.device.resume();
  }),
  set_battery: command("Set the battery level", { level: batteryLevel }, (e, { level }) =>
    e.device.setBattery(level),
  ),
  set_charging: command("Connect or remove the charger", { on: flag }, (e, { on }) =>
    e.device.setCharging(on),
  ),
  set_usb_disk: command("Let a computer use the disk", { on: flag }, (e, { on }) => {
    e.device.usbDisk = on;
  }),
  set_fault: command("Refuse to record, or null to record again", { fault }, (e, params) => {
    e.device.startRefusal = params.fault === null ? null : START_FAULTS[params.fault];
  }),
  drop_link: command("Lose the phone as if it went out of range", {}, (e) => e.device.dropLink()),
  add_recording: command(
    "Store a finished recording",
    { seconds: recordingSeconds, startedAt: optional(integer(1, 0xffffffff)) },
    (e, { seconds, startedAt }) => ({ sessionId: e.device.addRecording(seconds, startedAt) }),
  ),
  restart: command("Restart the device", {}, (e) => e.device.restart()),
  reset: command("Go back to the state at the start of the emulator", {}, (e) => e.reset()),
} satisfies Record<string, EmulatorCommand>;

export type EmulatorCommandName = keyof typeof emulatorCommands;

export const isEmulatorCommand = (name: string): name is EmulatorCommandName =>
  Object.hasOwn(emulatorCommands, name);
