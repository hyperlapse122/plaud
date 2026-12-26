import type { AppModel, AppState } from "@plaud/example-core";
import { afterEach, beforeEach, expect, test, vi } from "vite-plus/test";
import { FakeHost } from "./fakeHost";

let host: FakeHost;
let models: AppModel[];

beforeEach(() => {
  host = new FakeHost();
  models = [];
  vi.stubGlobal("NativeModules", { PlaudExample: host, PlaudBle: { call: () => undefined } });
  vi.stubGlobal("__RESPONSE_KEY__", undefined);
});

afterEach(async () => {
  await Promise.all(models.map((model) => model.close()));
  vi.unstubAllGlobals();
});

async function startApp() {
  vi.resetModules();
  const environment = await import("../src/environment");
  const app = await environment.openApp();
  models.push(app.model);
  await app.model.start();
  return { ...app, ...environment };
}

const when = (model: AppModel, condition: (state: AppState) => boolean): Promise<AppState> =>
  vi.waitFor(
    () => {
      const state = model.getState();
      expect(condition(state)).toBe(true);
      return state;
    },
    { timeout: 4000 },
  );

const isConnected = (state: AppState): boolean =>
  state.link.phase === "connected" && state.library.length > 0;

test("the simulated device and its recordings are the same after a new start", async () => {
  const first = await startApp();
  expect(first.isSimulated).toBe(false);
  expect(first.model.getState().stage).toBe("signedOut");
  await first.enterSimulator();

  const second = await startApp();
  expect(second.isSimulated).toBe(true);
  const { library } = await when(second.model, isConnected);
  await second.model.close();

  const third = await startApp();
  const again = await when(third.model, isConnected);
  expect(again.library.map((item) => item.sessionId)).toEqual(
    library.map((item) => item.sessionId),
  );
});

test("the simulation leaves no file and no account behind", async () => {
  const first = await startApp();
  await first.enterSimulator();
  const second = await startApp();
  await when(second.model, isConnected);
  await second.model.close();
  await second.leaveSimulator();
  expect([...host.files.keys()]).toEqual([]);

  const third = await startApp();
  expect(third.isSimulated).toBe(false);
  expect(third.model.getState().stage).toBe("signedOut");
});

test("a request that does not reach the server means that the phone is offline", async () => {
  vi.stubGlobal("__RESPONSE_KEY__", "00".repeat(16));
  vi.stubGlobal(
    "fetch",
    vi.fn(() => Promise.resolve(new Response("", { status: 499 }))),
  );
  const { model } = await startApp();
  const { toProblem } = await import("@plaud/example-core");
  const error: unknown = await model
    .signIn("person@example.com", "secret")
    .catch((e: unknown) => e);
  expect(toProblem(error).code).toBe("offline");
});
