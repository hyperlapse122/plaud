import {
  AccountRejectedError,
  DisconnectedError,
  type NearbyDevice,
  type NoteProCredentials,
  NoteProSession,
  type Radio,
} from "@hyperlapse122/plaud-protocol";
import { Problem, toProblem } from "./problem";

export type LinkState =
  | { readonly phase: "off"; readonly problem: Problem | null }
  | { readonly phase: "searching" | "connecting" | "connected" }
  | { readonly phase: "waiting"; readonly problem: Problem };

export interface LinkEvents {
  onState(state: LinkState): void;
  onSession(session: NoteProSession, device: NearbyDevice): void;
}

const SEARCH_MS = 20000;
const OPEN_MS = 30000;
/** Seconds before each new try. The last one repeats. */
const RETRY_SECONDS = [2, 2, 5, 10, 30];
/** A lost link can look like a refusal, but hardly twice in a row. */
const REFUSALS_TO_STOP = 2;

const nothingToClose = (): Promise<void> => Promise.resolve();

/** One period between `start` and `stop`. */
interface Run {
  stopped: boolean;
  /** Ends the connection, if there is one. */
  close: () => Promise<void>;
  /** Ends the current wait: a pause between tries, or a search that nobody needs any more. */
  wake: () => void;
}

/** Keeps a session with one device: searches for it, connects, and starts again when the link drops. */
export class DeviceLink {
  private run: Run | null = null;
  /** Settles when no earlier run uses the device any more. */
  private ended: Promise<void> = Promise.resolve();

  constructor(
    private readonly radio: Radio,
    private readonly events: LinkEvents,
  ) {}

  start(serial: string, credentials: NoteProCredentials): void {
    void this.end()?.close();
    const run: Run = { stopped: false, close: nothingToClose, wake: () => undefined };
    this.run = run;
    this.ended = this.keepConnected(run, this.ended, serial, credentials);
  }

  /** Skips the pause before the next try, for example when the app comes to the front. */
  retryNow(): void {
    this.run?.wake();
  }

  async stop(problem: Problem | null = null): Promise<void> {
    const run = this.end();
    this.events.onState({ phase: "off", problem });
    await run?.close();
  }

  private end(): Run | null {
    const { run } = this;
    this.run = null;
    if (!run) return null;
    run.stopped = true;
    run.wake();
    return run;
  }

  private async keepConnected(
    run: Run,
    previous: Promise<void>,
    serial: string,
    credentials: NoteProCredentials,
  ): Promise<void> {
    let refusals = 0;
    for (let failures = 0; !run.stopped; failures++) {
      let problem: Problem;
      try {
        this.events.onState({ phase: "searching" });
        // The phone refuses a second connection to a device, also while the first one still opens.
        await previous;
        if (run.stopped) return;
        const device = await this.find(run, serial);
        if (run.stopped) return;
        this.events.onState({ phase: "connecting" });
        const session = await openSession(run, device, credentials);
        failures = 0;
        refusals = 0;
        const closed = new Promise<Error>((resolve) => session.onClose(resolve));
        this.events.onState({ phase: "connected" });
        this.events.onSession(session, device);
        problem = toProblem(await closed);
        await session.close();
      } catch (error) {
        problem = toProblem(error);
        refusals = error instanceof AccountRejectedError ? refusals + 1 : 0;
        // Each search asks for the permission, so the next one needs a decision of the person.
        const isFinal = refusals === REFUSALS_TO_STOP || problem.code === "bluetoothDenied";
        if (isFinal && !run.stopped) return this.stop(problem);
      } finally {
        run.close = nothingToClose;
      }
      if (run.stopped) return;
      this.events.onState({ phase: "waiting", problem });
      await this.pause(run, RETRY_SECONDS[Math.min(failures, RETRY_SECONDS.length - 1)]! * 1000);
    }
  }

  private async find(run: Run, serial: string): Promise<NearbyDevice> {
    let stopScan = (): void => undefined;
    let timer: ReturnType<typeof setTimeout> | undefined;
    try {
      return await new Promise((resolve, reject) => {
        timer = setTimeout(() => reject(new Problem("deviceNotFound")), SEARCH_MS);
        run.wake = () => {
          if (run.stopped) reject(new DisconnectedError());
        };
        stopScan = this.radio.scan(
          (device) => {
            if (device.serial === serial) resolve(device);
          },
          (problem) => reject(new Problem(problem)),
        );
      });
    } finally {
      clearTimeout(timer);
      stopScan();
    }
  }

  private pause(run: Run, ms: number): Promise<void> {
    return new Promise((resolve) => {
      const timer = setTimeout(resolve, ms);
      run.wake = () => {
        clearTimeout(timer);
        resolve();
      };
    });
  }
}

/** The steps have time limits of their own, but the Bluetooth stack of the phone can stall between them. */
async function openSession(
  run: Run,
  device: NearbyDevice,
  credentials: NoteProCredentials,
): Promise<NoteProSession> {
  const connection = await device.connect();
  run.close = () => connection.disconnect().catch(() => undefined);
  const timer = setTimeout(() => void run.close(), OPEN_MS);
  try {
    if (run.stopped) throw new DisconnectedError();
    const session = await NoteProSession.open(connection, credentials);
    run.close = () => session.close();
    if (run.stopped) throw new DisconnectedError();
    return session;
  } catch (error) {
    await run.close();
    throw error;
  } finally {
    clearTimeout(timer);
  }
}
