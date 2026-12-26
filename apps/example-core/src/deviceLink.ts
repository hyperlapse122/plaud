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

/** One period between `start` and `stop`. */
interface Run {
  stopped: boolean;
  session: NoteProSession | null;
  /** Ends the current wait: a pause between tries, or a search that nobody needs any more. */
  wake: () => void;
}

/** Keeps a session with one device: searches for it, connects, and starts again when the link drops. */
export class DeviceLink {
  private run: Run | null = null;

  constructor(
    private readonly radio: Radio,
    private readonly events: LinkEvents,
  ) {}

  start(serial: string, credentials: NoteProCredentials): void {
    this.end();
    const run: Run = { stopped: false, session: null, wake: () => undefined };
    this.run = run;
    void this.keepConnected(run, serial, credentials);
  }

  /** Skips the pause before the next try, for example when the app comes to the front. */
  retryNow(): void {
    this.run?.wake();
  }

  async stop(problem: Problem | null = null): Promise<void> {
    const session = this.end();
    this.events.onState({ phase: "off", problem });
    await session?.close();
  }

  private end(): NoteProSession | null {
    const { run } = this;
    this.run = null;
    if (!run) return null;
    run.stopped = true;
    run.wake();
    return run.session;
  }

  private async keepConnected(
    run: Run,
    serial: string,
    credentials: NoteProCredentials,
  ): Promise<void> {
    for (let failures = 0; !run.stopped; failures++) {
      let problem: Problem;
      try {
        this.events.onState({ phase: "searching" });
        const device = await this.find(run, serial);
        if (run.stopped) return;
        this.events.onState({ phase: "connecting" });
        const session = await openSession(device, credentials);
        if (run.stopped) return void session.close();
        failures = 0;
        run.session = session;
        const closed = new Promise<Error>((resolve) => session.onClose(resolve));
        this.events.onState({ phase: "connected" });
        this.events.onSession(session, device);
        problem = toProblem(await closed);
        run.session = null;
        await session.close();
      } catch (error) {
        problem = toProblem(error);
        if (error instanceof AccountRejectedError && !run.stopped) return this.stop(problem);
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
  device: NearbyDevice,
  credentials: NoteProCredentials,
): Promise<NoteProSession> {
  const connection = await device.connect();
  const timer = setTimeout(() => void connection.disconnect().catch(() => undefined), OPEN_MS);
  try {
    return await NoteProSession.open(connection, credentials);
  } finally {
    clearTimeout(timer);
  }
}
