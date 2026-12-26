import {
  AppModel,
  type AppState,
  SIMULATED_SECRETS,
  memorySecrets,
  simulatorEnvironment,
} from "@plaud/example-core";
import { SimulatedNotePro } from "@hyperlapse122/plaud-protocol/simulator";
import { expoFiles } from "@hyperlapse122/plaud-react-native/expo-files";
import {
  type ReactNode,
  createContext,
  use,
  useEffect,
  useMemo,
  useState,
  useSyncExternalStore,
} from "react";
import { Directory, Paths } from "expo-file-system";
import { AppState as PhoneAppState } from "react-native";
import { libraryFiles, phoneEnvironment } from "@/phoneEnvironment";

const simulatorFolder = () => new Directory(Paths.document, "library-simulator");

interface App {
  readonly model: AppModel;
  readonly isSimulated: boolean;
  /** Address of a library file for the player and the share sheet. */
  fileUri(path: string): string;
  setSimulated(on: boolean): void;
}

const AppContext = createContext<App | null>(null);

function createModel(isSimulated: boolean): AppModel {
  if (!isSimulated) return new AppModel(phoneEnvironment());
  // Each simulated device makes new recordings, so copies from the last one would show twice.
  const folder = simulatorFolder();
  if (folder.exists) folder.delete();
  const files = expoFiles(folder);
  return new AppModel(
    simulatorEnvironment(new SimulatedNotePro(), files, memorySecrets(SIMULATED_SECRETS)),
  );
}

export function AppProvider({ children, model: given }: { children: ReactNode; model?: AppModel }) {
  const [isSimulated, setSimulated] = useState(false);
  const model = useMemo(() => given ?? createModel(isSimulated), [given, isSimulated]);

  useEffect(() => {
    void model.start();
    const subscription = PhoneAppState.addEventListener("change", (state) => {
      if (state === "active") model.wake();
    });
    return () => {
      subscription.remove();
      void model.close();
    };
  }, [model]);

  const app = useMemo<App>(() => {
    const files = isSimulated ? expoFiles(simulatorFolder()) : libraryFiles();
    return { model, isSimulated, setSimulated, fileUri: files.uri };
  }, [model, isSimulated]);
  return <AppContext value={app}>{children}</AppContext>;
}

export function useApp(): App {
  const app = use(AppContext);
  if (!app) throw new Error("AppProvider is missing");
  return app;
}

export function useAppState(): AppState {
  const { model } = useApp();
  return useSyncExternalStore(model.subscribe, model.getState);
}
