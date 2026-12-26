import { generateKeyPairSync } from "node:crypto";
import type { NearbyDevice } from "@hyperlapse122/plaud-protocol";
import { AccountError } from "@hyperlapse122/plaud-protocol/account";
import { SimulatedNotePro, memoryFiles } from "@hyperlapse122/plaud-protocol/simulator";
import { afterEach, beforeEach, expect, test, vi } from "vite-plus/test";
import {
  AppModel,
  type AppState,
  type Environment,
  SIMULATED_SECRETS,
  SIMULATED_SERIAL,
  accountServer,
  memorySecrets,
  missingRecordings,
  recordingDate,
  recordingTime,
  simulatorEnvironment,
  toProblem,
} from "../src/index";

const models: AppModel[] = [];

beforeEach(() => {
  // Nothing here may use the network. The first sign-in goes through the environment.
  vi.stubGlobal(
    "fetch",
    vi.fn(() => Promise.reject(new Error("the network is not allowed"))),
  );
});

afterEach(async () => {
  await Promise.all(models.splice(0).map((model) => model.close()));
  expect(fetch).not.toHaveBeenCalled();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

function setUp(
  options: {
    device?: SimulatedNotePro;
    signedIn?: boolean;
    change?: Partial<Environment>;
    files?: Map<string, Uint8Array>;
  } = {},
) {
  const device = options.device ?? new SimulatedNotePro({ recordingSeconds: [2, 3] });
  const secrets = memorySecrets(options.signedIn === false ? {} : SIMULATED_SECRETS);
  const environment = {
    ...simulatorEnvironment(device, memoryFiles(options.files), secrets),
    ...options.change,
  };
  const model = new AppModel(environment);
  models.push(model);
  return { device, secrets, environment, model };
}

function until(model: AppModel, condition: (state: AppState) => boolean): Promise<AppState> {
  return new Promise((resolve, reject) => {
    const check = (): void => {
      if (!condition(model.getState())) return;
      clearTimeout(timer);
      stop();
      resolve(model.getState());
    };
    const timer = setTimeout(() => {
      stop();
      reject(new Error(`the state never matched; link ${JSON.stringify(model.getState().link)}`));
    }, 4000);
    const stop = model.subscribe(check);
    check();
  });
}

const downloaded = (count: number) => (state: AppState) =>
  state.library.filter((item) => item.state === "stored").length === count &&
  state.transfer === null;

const problemOf = (action: Promise<unknown>): Promise<unknown> =>
  action.then(
    () => "no problem",
    (error: unknown) => toProblem(error).code,
  );

test("connects with stored credentials only and downloads every recording", async () => {
  const { device, model } = setUp();
  await model.start();
  const state = await until(model, downloaded(2));
  expect(state.stage).toBe("ready");
  expect(state.link.phase).toBe("connected");
  expect(state.status).toMatchObject({
    name: "Plaud Note Pro",
    firmware: 67585,
    battery: { level: 82, charging: false },
  });
  expect(state.library.map((item) => item.sessionId)).toEqual(device.sessionIds);
  expect(state.library.every((item) => item.audio !== null)).toBe(true);
  expect(state.library[1]!.seconds).toBeCloseTo(3, 1);
});

test("a first sign-in leads to the choice of a device and then to a connection", async () => {
  const { secrets, model } = setUp({ signedIn: false });
  await model.start();
  expect(model.getState().stage).toBe("signedOut");
  await model.signIn("person@example.com", "secret password");
  expect(model.getState().stage).toBe("noDevice");
  model.startSearch(() => undefined);
  const { nearby } = await until(model, (state) => state.nearby.length === 1);
  await model.chooseDevice(nearby[0]!);
  await until(model, downloaded(2));
  const stored = await Promise.all(
    ["account", "publicKey", "privateKey", "device"].map((key) => secrets.get(key)),
  );
  expect(stored.every((value) => value !== null)).toBe(true);
  expect(stored.join()).not.toContain("secret password");
});

test("registers a device that belongs to nobody before it connects", async () => {
  const registerDevice = vi.fn(async () => undefined);
  const { environment, model } = setUp({ signedIn: false });
  const cloud = { ...environment.cloud("", ""), registerDevice, isRegistered: async () => false };
  Object.assign(environment, { cloud: () => cloud });
  await model.start();
  await model.signIn("person@example.com", "x");
  model.startSearch(() => undefined);
  const { nearby } = await until(model, (state) => state.nearby.length === 1);
  await model.chooseDevice({ ...nearby[0]!, bound: false });
  expect(registerDevice).toHaveBeenCalledWith({
    serial: SIMULATED_SERIAL,
    name: "Plaud Note Pro",
    model: "881",
    versionCode: 67585,
  });
  await until(model, (state) => state.link.phase === "connected");
});

test("says why there is no list while a computer uses the device as a disk", async () => {
  vi.useFakeTimers();
  try {
    vi.spyOn(console, "warn").mockImplementation(() => undefined);
    const device = new SimulatedNotePro();
    device.usbDisk = true;
    const { model } = setUp({ device });
    await model.start();
    await vi.advanceTimersByTimeAsync(6000);
    expect(model.getState()).toMatchObject({ onDevice: null, listProblem: "usbDisk" });
    device.usbDisk = false;
    await model.refresh();
    expect(model.getState()).toMatchObject({ onDevice: { length: 3 }, listProblem: null });
  } finally {
    vi.useRealTimers();
  }
});

test("stops trying when the device belongs to another account", async () => {
  vi.useFakeTimers();
  try {
    const { model } = setUp({ device: new SimulatedNotePro({ accountId: "somebody-else" }) });
    await model.start();
    await vi.advanceTimersByTimeAsync(15000);
    expect(model.getState().link).toMatchObject({
      phase: "off",
      problem: { code: "accountRejected" },
    });
  } finally {
    vi.useRealTimers();
  }
});

test("connects again after a link that breaks during the handshake", async () => {
  vi.useFakeTimers();
  try {
    const device = new SimulatedNotePro();
    const connect = vi
      .spyOn(device, "connect")
      .mockReturnValueOnce(new SimulatedNotePro({ accountId: "never answers" }).connect());
    const { model } = setUp({ device });
    await model.start();
    await vi.advanceTimersByTimeAsync(6000);
    expect(model.getState().link.phase).toBe("waiting");
    await vi.advanceTimersByTimeAsync(5000);
    expect(model.getState().link.phase).toBe("connected");
    expect(connect).toHaveBeenCalledTimes(2);
  } finally {
    vi.useRealTimers();
  }
});

test("a new connection waits for the end of one that still opens", async () => {
  const device = new SimulatedNotePro();
  const connect = device.connect.bind(device);
  let finishOpening = (): void => undefined;
  const opened = new Promise<void>((resolve) => {
    finishOpening = resolve;
  });
  let open = 0;
  const { radio } = simulatorEnvironment(device, memoryFiles(), memorySecrets());
  const oneConnection: Environment["radio"] = {
    scan: (onDevice, onProblem) =>
      radio.scan(
        (nearby) =>
          onDevice({
            ...nearby,
            connect: async () => {
              if (open > 0) throw new Error("The device is already connected");
              open++;
              await opened;
              const connection = connect();
              const disconnect = connection.disconnect.bind(connection);
              connection.disconnect = async () => {
                open = 0;
                await disconnect();
              };
              return connection;
            },
          }),
        onProblem,
      ),
  };
  const { model } = setUp({ device, change: { radio: oneConnection } });
  const problems: unknown[] = [];
  model.subscribe(() => {
    const { link } = model.getState();
    if (link.phase === "waiting") problems.push(link.problem.code);
  });
  await model.start();
  await until(model, (state) => state.link.phase === "connecting");
  await model.disconnect();
  model.connect();
  // Long enough for a second search to find the device.
  await new Promise((resolve) => setTimeout(resolve, 1500));
  finishOpening();
  await until(model, (state) => state.link.phase === "connected");
  expect(problems).toEqual([]);
});

test("asks for a refused permission only when the person connects", async () => {
  vi.useFakeTimers();
  try {
    const scan = vi.fn((_: unknown, onProblem: (problem: "bluetoothDenied") => void) => {
      onProblem("bluetoothDenied");
      return () => undefined;
    });
    const { model } = setUp({ change: { radio: { scan } } });
    await model.start();
    await vi.advanceTimersByTimeAsync(60000);
    model.wake();
    await vi.advanceTimersByTimeAsync(0);
    expect(scan).toHaveBeenCalledTimes(1);
    expect(model.getState().link).toMatchObject({
      phase: "off",
      problem: { code: "bluetoothDenied" },
    });
    model.connect();
    await vi.advanceTimersByTimeAsync(0);
    expect(scan).toHaveBeenCalledTimes(2);
  } finally {
    vi.useRealTimers();
  }
});

test("starts nothing after it is closed", async () => {
  const scan = vi.fn(() => () => undefined);
  const { model } = setUp({ change: { radio: { scan } } });
  const starting = model.start();
  await model.close();
  await starting;
  expect(scan).not.toHaveBeenCalled();
  expect(model.getState().link.phase).toBe("off");
});

test("connects again after the link drops", async () => {
  const { device, model } = setUp();
  await model.start();
  await until(model, downloaded(2));
  device.dropLink();
  const waiting = await until(model, (state) => state.link.phase === "waiting");
  expect(waiting).toMatchObject({ link: { problem: { code: "disconnected" } }, status: null });
  model.wake();
  await until(model, (state) => state.status?.battery != null);
});

test("says why it cannot search", async () => {
  const { model } = setUp({
    change: {
      radio: {
        scan(_, onProblem) {
          onProblem("bluetoothOff");
          return () => undefined;
        },
      },
    },
  });
  await model.start();
  await until(
    model,
    (state) => state.link.phase === "waiting" && state.link.problem.code === "bluetoothOff",
  );
});

test("records, pauses, resumes, stops, and downloads the new recording", async () => {
  let now = 1_800_000_000_000;
  vi.spyOn(Date, "now").mockImplementation(() => now);
  const { model } = setUp({
    device: new SimulatedNotePro({ recordingSeconds: [], now: () => now }),
  });
  await model.start();
  await until(model, (state) => state.onDevice !== null);
  await model.connected().startRecording();
  expect(model.getState().recorder).toMatchObject({ phase: "recording", recordedMs: 0 });
  expect(await problemOf(model.connected().startRecording())).toBe("recordingActive");
  expect(await problemOf(model.connected().rename("Desk"))).toBe("recordingActive");
  now += 2000;
  await model.connected().pauseRecording();
  expect(model.getState().recorder).toMatchObject({ phase: "paused", recordedMs: 2000 });
  now += 60000;
  await model.connected().resumeRecording();
  now += 1000;
  await model.connected().stopRecording();
  expect(model.getState().recorder).toEqual({ phase: "idle" });
  await until(model, downloaded(1));
  expect(model.getState().library[0]!.seconds).toBeCloseTo(3, 1);
});

test("follows a recording that starts and stops with the button of the device", async () => {
  const { device, model } = setUp({ device: new SimulatedNotePro({ recordingSeconds: [] }) });
  await model.start();
  await until(model, (state) => state.onDevice !== null);
  device.pressRecord();
  expect(model.getState().recorder.phase).toBe("recording");
  device.pressRecord();
  await until(model, downloaded(1));
});

test("finds a recording that runs already when it connects", async () => {
  const { device, model } = setUp();
  device.pressRecord();
  await model.start();
  const { recorder, onDevice } = await until(
    model,
    (state) => state.status?.name !== undefined && state.recorder.phase !== "idle",
  );
  expect(recorder.phase).toBe("recording");
  expect(onDevice).toBeNull();
});

test("a recording interrupts a download, which continues when the recording ends", async () => {
  const { device, model } = setUp({ device: new SimulatedNotePro({ recordingSeconds: [400] }) });
  await model.start();
  const { transfer } = await until(model, (state) => (state.transfer?.bytes ?? 0) > 0);
  device.pressRecord();
  await until(model, (state) => state.transfer === null);
  expect(model.getState().failures.size).toBe(0);
  expect(model.getState().library).toEqual([]);
  device.pressRecord();
  const resumed = await until(model, (state) => state.transfer?.sessionId === transfer!.sessionId);
  expect(resumed.transfer!.bytes).toBeGreaterThanOrEqual(transfer!.bytes);
  await until(model, downloaded(2));
}, 20000);

test("stopping the downloads also stops the ones that wait", async () => {
  const { model } = setUp({ device: new SimulatedNotePro({ recordingSeconds: [400, 400] }) });
  await model.start();
  await until(model, (state) => (state.transfer?.bytes ?? 0) > 0);
  await model.refresh();
  expect(model.getState().transfer).not.toBeNull();
  const waiting = model.startDownload();
  model.cancelDownload();
  await waiting;
  expect(model.getState()).toMatchObject({ transfer: null, library: [] });
});

test("a recording is missing when the phone never had it or has a shorter one", () => {
  const copy = { sha256: "", title: null, audio: null };
  const onDevice = [1, 2, 3, 4, 5].map((sessionId) => ({ sessionId, size: 100 }));
  const library = [
    { ...copy, sessionId: 2, size: 100, state: "stored" as const },
    { ...copy, sessionId: 3, size: 60, state: "stored" as const },
    { ...copy, sessionId: 4, size: 60, state: "trashed" as const },
    { ...copy, sessionId: 5, size: 60, state: "purged" as const },
  ];
  expect(missingRecordings(onDevice, library)).toEqual([1, 3]);
  expect(missingRecordings(null, library)).toEqual([]);
});

test("deletes from the device only with a verified copy, unless the person accepts the loss", async () => {
  const { device, secrets, model } = setUp();
  await secrets.set("autoDownload", "off");
  await model.start();
  await until(model, (state) => state.onDevice?.length === 2);
  const [older, newer] = device.sessionIds as [number, number];
  expect(model.getState().library).toEqual([]);
  expect(await problemOf(model.deleteFromDevice([older]))).toBe("noCopy");
  expect(device.sessionIds).toEqual([older, newer]);
  await model.startDownload([older]);
  expect(await model.findDeletable()).toMatchObject([{ sessionId: older }]);
  await model.deleteFromDevice([older]);
  await model.deleteFromDevice([newer], { withoutCopy: true });
  expect(model.getState().onDevice).toEqual([]);
  expect(model.getState().library).toMatchObject([{ sessionId: older, state: "stored" }]);
});

test("a deletion counts when a recording starts right after it", async () => {
  const { device, model } = setUp();
  await model.start();
  await until(model, downloaded(2));
  const [sessionId] = device.sessionIds as [number];
  const { session } = model.connected();
  const list = session.listRecordings.bind(session);
  session.listRecordings = async () => {
    const entries = await list();
    // The list that proves the deletion.
    if (!entries.some((entry) => entry.sessionId === sessionId)) device.pressRecord();
    return entries;
  };
  const warn = vi.spyOn(console, "warn").mockImplementation(() => undefined);
  await model.deleteFromDevice([sessionId]);
  expect(warn).toHaveBeenCalledOnce();
  expect(device.sessionIds).not.toContain(sessionId);
});

test("renames, trashes, restores and purges recordings on the phone", async () => {
  const files = new Map<string, Uint8Array>();
  const { device, model } = setUp({ files });
  await model.start();
  await until(model, downloaded(2));
  const [older, newer] = device.sessionIds as [number, number];
  await model.rename(older, "팀 회의 / 3월");
  expect(model.getState().library[0]!.audio).toMatch(/ 팀 회의 3월\.ogg$/);
  await model.moveToTrash(older);
  await model.restore(older);
  expect(model.getState().library[0]).toMatchObject({ state: "stored", title: "팀 회의 3월" });
  await model.moveToTrash(newer);
  await model.emptyTrash();
  expect(model.getState().library[1]!.state).toBe("purged");
  expect([...files.keys()].some((path) => path.includes(String(newer)))).toBe(false);
  await model.refresh();
  expect(model.getState().library[1]!.state).toBe("purged");
});

test("renames and restores a copy that the key does not open", async () => {
  const { model, environment } = setUp();
  await model.start();
  const { library } = await until(model, downloaded(2));
  const { sessionId } = library[0]!;
  await model.close();
  const { privateKey } = generateKeyPairSync("rsa", {
    modulusLength: 2048,
    publicKeyEncoding: { type: "spki", format: "pem" },
    privateKeyEncoding: { type: "pkcs8", format: "pem" },
  });
  const files = new Map<string, Uint8Array>();
  const other = new AppModel({
    ...environment,
    files: memoryFiles(files),
    secrets: memorySecrets({ ...SIMULATED_SECRETS, privateKey }),
  });
  models.push(other);
  // The session needs the right key, so the copy comes from the first phone.
  const original = await environment.files.read(`originals/${sessionId}.bin`);
  const index = await environment.files.read("library.json");
  files.set(`originals/${sessionId}.bin`, original!);
  files.set("library.json", index!);
  await other.start();
  await other.rename(sessionId, "Meeting");
  await other.moveToTrash(sessionId);
  await other.restore(sessionId);
  expect(other.getState().library.find((item) => item.sessionId === sessionId)).toMatchObject({
    state: "stored",
    title: "Meeting",
    audio: null,
  });
});

test("changes settings and reads them back", async () => {
  const { device, model } = setUp();
  await model.start();
  await until(model, downloaded(2));
  await model.connected().setBatteryMode("automatic");
  await model.connected().setBeacon(true);
  await model.connected().rename("책상 녹음기");
  await model.connected().setUsbDisk(true);
  expect(await problemOf(model.connected().rename("열두 글자를 넘는 긴 이름입니다"))).toBe(
    "nameTooLong",
  );
  await model.refresh();
  expect(model.getState().status).toMatchObject({
    batteryMode: "automatic",
    beacon: true,
    name: "책상 녹음기",
  });
  expect(device.name).toBe("책상 녹음기");
});

test("signing out removes every secret and keeps the recordings", async () => {
  const files = new Map<string, Uint8Array>();
  const { secrets, model } = setUp({ files });
  await model.start();
  await until(model, downloaded(2));
  await model.signOut();
  expect(model.getState()).toMatchObject({ stage: "signedOut", serial: null, status: null });
  for (const key of ["account", "publicKey", "privateKey", "device"])
    expect(await secrets.get(key)).toBeNull();
  expect([...files.keys()].filter((path) => path.endsWith(".ogg"))).toHaveLength(2);
});

test("reports an update only for a newer firmware, and an expired sign-in as such", async () => {
  const { environment, model } = setUp();
  const cloud = environment.cloud("", "");
  let answer: () => Promise<never> | ReturnType<typeof cloud.getFirmwareVersion> = () =>
    cloud.getFirmwareVersion("881", "V67585");
  Object.assign(environment, { cloud: () => ({ ...cloud, getFirmwareVersion: () => answer() }) });
  await model.start();
  await until(model, downloaded(2));
  expect(await model.findFirmwareUpdate()).toBeNull();
  answer = () => cloud.getFirmwareVersion("881", "V67586");
  expect(await model.findFirmwareUpdate()).toBe("V67586");
  answer = () => Promise.reject(new AccountError("expired", 401));
  expect(await problemOf(model.findFirmwareUpdate())).toBe("signInExpired");
});

test("ignores an advertisement of another device", async () => {
  const { device, model } = setUp({
    change: {
      radio: {
        scan(onDevice) {
          const nearby = {
            id: "x",
            serial: "8810000000009999",
            versionCode: 1,
            bound: true,
            connect: vi.fn(),
          } satisfies NearbyDevice;
          onDevice(nearby);
          expect(nearby.connect).not.toHaveBeenCalled();
          return () => undefined;
        },
      },
    },
  });
  await model.start();
  expect(model.getState().link.phase).toBe("searching");
  expect(device.sessionIds).toHaveLength(2);
});

test("says so when the phone does not give the stored account, and can try again", async () => {
  const { model, secrets } = setUp();
  const report = vi.spyOn(console, "error").mockImplementation(() => undefined);
  const get = vi.spyOn(secrets, "get").mockRejectedValue(new Error("the keychain is locked"));
  await model.start();
  expect(model.getState().stage).toBe("failed");
  get.mockRestore();
  report.mockRestore();
  await model.start();
  expect(model.getState().stage).toBe("ready");
});

test("refuses to sign in without a response key before it sends the password", async () => {
  const { model } = setUp({ signedIn: false, change: accountServer({}) });
  await model.start();
  expect(await problemOf(model.signIn("person@example.com", "secret"))).toBe("responseKeyMissing");
});

test("explains a refused password and a request that does not reach the server", async () => {
  const signIn = (fetch: () => Promise<never>) =>
    problemOf(accountServer({ responseKey: "x", fetch }).signIn("person@example.com", "secret"));
  expect(await signIn(() => Promise.reject(new AccountError("no", 401)))).toBe("wrongPassword");
  expect(await signIn(() => Promise.reject(new TypeError("Network request failed")))).toBe(
    "offline",
  );
});

test("writes dates in both languages", () => {
  const afternoon = new Date(new Date().getFullYear(), 2, 5, 14, 7);
  const seconds = afternoon.getTime() / 1000;
  const [enDay, koDay] = ["en-US", "ko-KR"].map((locale) =>
    afternoon.toLocaleDateString(locale, { weekday: "short" }),
  );
  expect(recordingDate(seconds, "en")).toBe(`${enDay}, March 5`);
  expect(recordingDate(seconds, "ko")).toBe(`3월 5일 (${koDay})`);
  expect(recordingTime(seconds, "en")).toBe("2:07 PM");
  expect(recordingTime(seconds, "ko")).toBe("오후 2:07");
  expect(recordingDate(new Date(2020, 0, 2).getTime() / 1000, "en")).toBe("January 2, 2020");
});
