import {
  type NearbyDevice,
  NoReplyError,
  type NoteProSession,
} from "@hyperlapse122/plaud-protocol";
import {
  type FileResult,
  RecordingLibrary,
  type RecordingSource,
  type SourceRecording,
  type StoredRecording,
  deleteFromSource,
  planCleanup,
  rsaDecryptor,
  syncRecordings,
} from "@hyperlapse122/plaud-protocol/library";
import { Account, type StoredDevice } from "./account";
import { ConnectedDevice, type DeviceStatus, type Recorder } from "./connectedDevice";
import { DeviceLink, type LinkState } from "./deviceLink";
import type { Environment } from "./environment";
import { Problem, type ProblemCode, toProblem } from "./problem";
import { missingRecordings } from "./recordingList";
import { Store } from "./store";

export interface Transfer {
  readonly sessionId: number;
  readonly bytes: number;
  readonly size: number;
  /** Recordings that wait after this one. */
  readonly waiting: number;
}

export interface AppState {
  /** `loading` until the stored account is read, and `failed` when that is not possible. */
  readonly stage: "loading" | "failed" | "signedOut" | "noDevice" | "ready";
  readonly serial: string | null;
  readonly nearby: readonly NearbyDevice[];
  readonly link: LinkState;
  /** Null while no device is connected. */
  readonly status: DeviceStatus | null;
  readonly recorder: Recorder;
  /** The last list that the device sent. Null before the first one. */
  readonly onDevice: readonly SourceRecording[] | null;
  /** Why the device sent no list the last time, or null. */
  readonly listProblem: ProblemCode | null;
  readonly library: readonly StoredRecording[];
  readonly transfer: Transfer | null;
  /** Recordings that the last download did not get, or that cannot be played. */
  readonly failures: ReadonlyMap<number, ProblemCode>;
  readonly autoDownload: boolean;
}

const INITIAL: AppState = {
  stage: "loading",
  serial: null,
  nearby: [],
  link: { phase: "off", problem: null },
  status: null,
  recorder: { phase: "idle" },
  onDevice: null,
  listProblem: null,
  library: [],
  transfer: null,
  failures: new Map(),
  autoDownload: true,
};

const PROGRESS_INTERVAL_MS = 250;
const BATTERY_INTERVAL_MS = 60000;
const PROJECT_CODE_LENGTH = 3;

/** What the app does, without its screens. One instance works with one account and one device. */
export class AppModel {
  private readonly store = new Store<AppState>(INITIAL);
  private readonly link: DeviceLink;
  private account: Account | null = null;
  private library: RecordingLibrary | null = null;
  private device: ConnectedDevice | null = null;
  private stopScan: (() => void) | null = null;
  private download: Promise<void> | null = null;
  /** Goes up when a person or a disconnect ends the downloads that run or wait. */
  private cancellations = 0;
  /** Goes up when `close` ends the work, so that a start or a sign-in from before does not go on. */
  private closings = 0;

  constructor(private readonly environment: Environment) {
    this.link = new DeviceLink(environment.radio, {
      onState: (link) => this.handleLink(link),
      onSession: (session, nearby) => void this.handleSession(session, nearby),
    });
  }

  readonly getState = this.store.get;
  readonly subscribe = this.store.subscribe;

  async start(): Promise<void> {
    const { closings } = this;
    this.store.set({ stage: "loading" });
    try {
      this.store.set({
        autoDownload: (await this.environment.secrets.get("autoDownload")) !== "off",
      });
      await this.useAccount(await Account.load(this.environment), closings);
    } catch (error) {
      console.error("the app did not start:", toProblem(error).message);
      this.store.set({ stage: "failed" });
    }
  }

  /** Ends all work, for example before the app changes to the simulator. */
  async close(): Promise<void> {
    this.closings++;
    this.stopSearch();
    this.cancelDownload();
    await this.link.stop();
    // The download still stores the part that it has.
    await this.download?.catch(() => undefined);
  }

  async signIn(email: string, password: string): Promise<void> {
    const { closings } = this;
    await this.useAccount(await Account.signIn(this.environment, email, password), closings);
  }

  /** Recordings on the phone stay. */
  async signOut(): Promise<void> {
    await this.close();
    await this.account?.signOut();
    await this.useAccount(null);
  }

  private async useAccount(account: Account | null, closings = this.closings): Promise<void> {
    const library =
      account &&
      (await RecordingLibrary.open(this.environment.files, rsaDecryptor(account.privateKeyPem)));
    if (closings !== this.closings) return;
    this.account = account;
    this.library = library;
    this.showLibrary();
    this.store.set({
      stage: account === null ? "signedOut" : account.device ? "ready" : "noDevice",
      serial: account?.device?.serial ?? null,
      onDevice: null,
      failures: new Map(),
    });
    if (account?.device) this.connect();
  }

  // Device selection

  startSearch(onProblem: (problem: Problem) => void): void {
    this.stopSearch();
    this.store.set({ nearby: [] });
    this.stopScan = this.environment.radio.scan(
      (device) => {
        const others = this.getState().nearby.filter((item) => item.serial !== device.serial);
        if (others.length === this.getState().nearby.length)
          this.store.set({ nearby: [...others, device] });
      },
      (problem) => onProblem(new Problem(problem)),
    );
  }

  stopSearch(): void {
    this.stopScan?.();
    this.stopScan = null;
  }

  /**
   * Takes this device from now on. A device that belongs to nobody stores the account at the first connection, so ask the
   * person before.
   */
  async chooseDevice(nearby: NearbyDevice): Promise<void> {
    const account = this.signedInAccount();
    this.stopSearch();
    const signature = await account.cloud.signSerial(nearby.serial);
    if (nearby.bound === false) await this.register(account, nearby);
    await account.saveDevice({ serial: nearby.serial, signature, name: "" });
    this.store.set({ stage: "ready", serial: nearby.serial, onDevice: null });
    this.connect();
  }

  private async register(account: Account, nearby: NearbyDevice): Promise<void> {
    const model = nearby.serial.slice(0, PROJECT_CODE_LENGTH);
    if (await account.cloud.isRegistered(nearby.serial, model)) return;
    await account.cloud.registerDevice({
      serial: nearby.serial,
      name: "Plaud Note Pro",
      model,
      versionCode: nearby.versionCode,
    });
  }

  /** The device stays bound to the account. */
  async forgetDevice(): Promise<void> {
    await this.close();
    await this.signedInAccount().saveDevice(null);
    this.store.set({ stage: "noDevice", serial: null, onDevice: null, nearby: [] });
  }

  // Connection

  connect(): void {
    const account = this.signedInAccount();
    if (account.device) this.link.start(account.device.serial, account.credentials(account.device));
  }

  async disconnect(): Promise<void> {
    this.cancelDownload();
    await this.link.stop();
  }

  /** Call when the app comes to the front. */
  wake(): void {
    this.link.retryNow();
    this.device?.refresh().catch(() => undefined);
  }

  private handleLink(link: LinkState): void {
    if (link.phase !== "connected") this.device = null;
    this.store.set(
      link.phase === "connected"
        ? { link }
        : { link, status: null, recorder: { phase: "idle" }, listProblem: null },
    );
  }

  private async handleSession(session: NoteProSession, nearby: NearbyDevice): Promise<void> {
    const account = this.signedInAccount();
    const stored = account.device;
    if (stored?.serial !== nearby.serial) return;
    const device = new ConnectedDevice(session, stored.name || "Plaud Note Pro", {
      onStatus: (status) => this.store.set({ status }),
      onRecorder: (recorder) => this.store.set({ recorder }),
      onRecordingSaved: () => void this.updateRecordings().catch(reportUnlessClosed),
    });
    this.device = device;
    const reportUnlessClosed = (error: unknown): void => {
      if (!session.isClosed) console.warn("reading the device failed:", toProblem(error).message);
    };
    const battery = setInterval(
      () => void device.refreshBattery().catch(() => undefined),
      BATTERY_INTERVAL_MS,
    );
    session.onClose(() => clearInterval(battery));
    try {
      await device.refresh();
      if (device.name !== stored.name)
        await account.saveDevice({ ...stored, name: device.name } satisfies StoredDevice);
      await this.updateRecordings();
    } catch (error) {
      // The link reports a lost connection. Other failures leave values empty, and the person can refresh.
      reportUnlessClosed(error);
    }
  }

  /** Reads the status and the recordings again. */
  async refresh(): Promise<void> {
    await this.connected().refresh();
    await this.updateRecordings();
  }

  /** For commands of the connected device. */
  connected(): ConnectedDevice {
    if (!this.device) throw new Problem("disconnected");
    return this.device;
  }

  // Recordings on the device

  private async updateRecordings(): Promise<void> {
    if (this.connected().isRecording) return;
    await this.readList();
    if (this.getState().autoDownload) this.downloadInBackground();
  }

  private downloadInBackground(): void {
    const { session } = this.connected();
    this.startDownload().catch((error: unknown) => {
      if (!session.isClosed)
        console.warn("the automatic download failed:", toProblem(error).message);
    });
  }

  private async readList(): Promise<void> {
    const { session } = this.connected();
    try {
      this.store.set({ onDevice: await session.listRecordings(), listProblem: null });
    } catch (error) {
      // The device answers other commands while a computer uses it as a disk.
      const problem =
        error instanceof NoReplyError ? new Problem("usbDisk", error.message) : toProblem(error);
      if (!session.isClosed) this.store.set({ listProblem: problem.code });
      throw problem;
    }
  }

  async setAutoDownload(on: boolean): Promise<void> {
    this.store.set({ autoDownload: on });
    await this.environment.secrets.set("autoDownload", on ? "on" : "off");
    if (on && this.device && !this.device.isRecording) this.downloadInBackground();
  }

  /** Downloads the given recordings, or every one that is not on the phone. Newest first. */
  async startDownload(sessionIds?: readonly number[]): Promise<void> {
    const { cancellations } = this;
    while (this.download) await this.download.catch(() => undefined);
    if (cancellations !== this.cancellations) return;
    const device = this.connected();
    if (device.isRecording) throw new Problem("recordingActive");
    const wanted =
      sessionIds ?? missingRecordings(this.getState().onDevice, this.getState().library);
    if (wanted.length === 0) return;
    this.download = this.downloadAll(
      device,
      [...wanted].sort((a, b) => b - a),
    ).finally(() => {
      this.download = null;
      this.store.set({ transfer: null });
    });
    await this.download;
  }

  /** The part that is on the phone stays, and the next download continues there. */
  cancelDownload(): void {
    this.cancellations++;
  }

  private async downloadAll(device: ConnectedDevice, sessionIds: readonly number[]): Promise<void> {
    const library = this.openLibrary();
    const { cancellations } = this;
    const isInterrupted = (): boolean =>
      cancellations !== this.cancellations || device.isRecording || device.session.isClosed;
    const source = stoppable(device.session.source(), isInterrupted);
    const failures = new Map(this.getState().failures);
    for (const sessionId of sessionIds) {
      if (library.get(sessionId)?.state === "purged") await library.forgetPurged(sessionId);
    }
    for (const [index, sessionId] of sessionIds.entries()) {
      if (isInterrupted()) return;
      let shown = 0;
      const [result] = await syncRecordings(source, library, {
        sessionIds: [sessionId],
        onProgress: (_, bytes, size) => {
          const now = Date.now();
          if (now - shown < PROGRESS_INTERVAL_MS) return;
          shown = now;
          this.store.set({
            transfer: { sessionId, bytes, size, waiting: sessionIds.length - index - 1 },
          });
        },
      });
      if (result?.result === "failed" && isInterrupted()) return;
      if (result?.result === "failed") failures.set(sessionId, "transferStopped");
      else if (result && "audioError" in result && result.audioError !== null)
        failures.set(sessionId, "notPlayable");
      else failures.delete(sessionId);
      this.showLibrary();
      this.store.set({ failures: new Map(failures) });
    }
  }

  /** The device moves the recording to its own trash. Without `withoutCopy`, the phone must have a verified copy. */
  async deleteFromDevice(
    sessionIds: readonly number[],
    options: { readonly withoutCopy?: boolean } = {},
  ): Promise<void> {
    const { session } = this.connected();
    try {
      await deleteFromSource(session.source(), this.openLibrary(), sessionIds, options);
    } finally {
      // The deletion counts, also when the list cannot be read now, for example during a recording.
      await this.readList().catch((error: unknown) => {
        if (!session.isClosed) console.warn("reading the list failed:", toProblem(error).message);
      });
    }
  }

  /** Recordings on the device that have a verified copy on the phone. */
  async findDeletable(): Promise<readonly SourceRecording[]> {
    return (await planCleanup(this.connected().session.source(), this.openLibrary())).delete;
  }

  // Recordings on the phone

  async rename(sessionId: number, title: string): Promise<void> {
    await this.change((library) => library.rename(sessionId, title));
  }

  async moveToTrash(sessionId: number): Promise<void> {
    await this.change((library) => library.trash(sessionId));
  }

  async restore(sessionId: number): Promise<void> {
    await this.change((library) => library.restore(sessionId));
  }

  async emptyTrash(): Promise<void> {
    await this.change((library) => library.emptyTrash());
  }

  private async change(
    action: (library: RecordingLibrary) => Promise<FileResult | StoredRecording | number[]>,
  ): Promise<void> {
    const result = await action(this.openLibrary());
    this.showLibrary();
    if ("result" in result && ["conflict", "missing", "failed"].includes(result.result)) {
      throw new Problem("fileFailed", result.error ?? result.result);
    }
  }

  private showLibrary(): void {
    this.store.set({ library: this.library?.recordings() ?? [] });
  }

  private openLibrary(): RecordingLibrary {
    if (!this.library) throw new Problem("unexpected", "the library is not open");
    return this.library;
  }

  // Server

  /** The newest firmware that the server offers, or null when the device has it. */
  async findFirmwareUpdate(): Promise<string | null> {
    const { serial, status } = this.getState();
    if (!serial || !status) throw new Problem("disconnected");
    const model = serial.slice(0, PROJECT_CODE_LENGTH);
    const latest = await this.signedInAccount().cloud.getFirmwareVersion(
      model,
      `V${status.firmware}`,
    );
    return latest.versionCode > status.firmware ? latest.version : null;
  }

  private signedInAccount(): Account {
    if (!this.account) throw new Problem("signInExpired", "no account");
    return this.account;
  }
}

/** Lets `syncRecordings` read no further once `isStopped` returns true. It then keeps the part that it has. */
function stoppable(source: RecordingSource, isStopped: () => boolean): RecordingSource {
  return {
    list: () => source.list(),
    async *read(recording, startOffset) {
      if (isStopped()) throw new Problem("transferStopped");
      for await (const chunk of source.read(recording, startOffset)) {
        yield chunk;
        if (isStopped()) throw new Problem("transferStopped");
      }
    },
  };
}
