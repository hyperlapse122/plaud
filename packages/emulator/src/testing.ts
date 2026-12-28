import { type RunningEmulator, type StartEmulatorOptions, startEmulator } from "./server.js";

/** Runs `use` with a new emulator on a free port, and closes the emulator in each case. */
export async function withEmulator<Result>(
  options: StartEmulatorOptions,
  use: (emulator: RunningEmulator) => Result | Promise<Result>,
): Promise<Result> {
  const emulator = await startEmulator({ port: 0, ...options });
  try {
    return await use(emulator);
  } finally {
    await emulator.close();
  }
}
