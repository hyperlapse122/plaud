import {
  type ReactNode,
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
  useSyncExternalStore,
} from "@lynx-js/react";
import type { AppState } from "@plaud/example-core";
import { type OpenApp, enterSimulator, leaveSimulator, openApp } from "../environment";
import { showProblem } from "../host/dialogs";
import { callHost, onHostEvent } from "../host/host";

export type Route =
  | { readonly screen: "signIn" }
  | { readonly screen: "recording"; readonly sessionId: number }
  /** Names a recording when `sessionId` is there, and the device otherwise. */
  | { readonly screen: "rename"; readonly sessionId?: number }
  | { readonly screen: "trash" };

export type Tab = "recordings" | "device" | "settings";

interface App extends OpenApp {
  /** Screens above the first one. */
  readonly routes: readonly Route[];
  readonly tab: Tab;
  open(route: Route): void;
  goBack(): void;
  setTab(tab: Tab): void;
  setSimulated(isOn: boolean): Promise<void>;
}

const AppContext = createContext<App | null>(null);

interface Props {
  readonly children: ReactNode;
  readonly failure: (retry: () => void) => ReactNode;
}

export function AppProvider({ children, failure }: Props) {
  const [current, setCurrent] = useState<OpenApp | "failed" | null>(null);
  const [routes, setRoutes] = useState<readonly Route[]>([]);
  const [tab, setTab] = useState<Tab>("recordings");

  const start = useCallback(async (): Promise<void> => {
    try {
      const app = await openApp();
      setRoutes([]);
      setTab("recordings");
      setCurrent(app);
      await app.model.start();
    } catch (error) {
      console.error("the app did not start:", String(error));
      setCurrent("failed");
    }
  }, []);
  useEffect(() => void start(), [start]);

  const opened = current === "failed" ? null : current;
  const goBack = useCallback(() => setRoutes((all) => all.slice(0, -1)), []);

  useEffect(() => onHostEvent("foreground", () => opened?.model.wake()), [opened]);
  useEffect(
    () =>
      onHostEvent("back", () => {
        if (routes.length > 0) goBack();
        else if (tab !== "recordings") setTab("recordings");
        else void callHost("leave");
      }),
    [routes, tab, goBack],
  );

  const app = useMemo<App | null>(
    () =>
      opened && {
        ...opened,
        routes,
        tab,
        goBack,
        setTab,
        open: (route) => setRoutes((all) => [...all, route]),
        async setSimulated(isOn) {
          try {
            await opened.model.close();
            await (isOn ? enterSimulator() : leaveSimulator());
            await start();
          } catch (error) {
            await showProblem(error);
          }
        },
      },
    [opened, routes, tab, goBack, start],
  );
  if (current === "failed") return <>{failure(() => void start())}</>;
  return app && <AppContext.Provider value={app}>{children}</AppContext.Provider>;
}

export function useApp(): App {
  const app = useContext(AppContext);
  if (!app) throw new Error("AppProvider is missing");
  return app;
}

export function useAppState(): AppState {
  const { model } = useApp();
  return useSyncExternalStore(model.subscribe, model.getState);
}
