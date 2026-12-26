import { useCallback, useRef, useState } from "@lynx-js/react";
import { showProblem } from "../host/dialogs";

/** Runs one action at a time, so a second tap does nothing, and shows what went wrong. */
export function useAction(): {
  readonly isBusy: boolean;
  readonly run: (action: () => Promise<void>) => void;
} {
  const [isBusy, setBusy] = useState(false);
  const isRunning = useRef(false);
  const run = useCallback((action: () => Promise<void>) => {
    if (isRunning.current) return;
    isRunning.current = true;
    setBusy(true);
    action()
      .catch(showProblem)
      .finally(() => {
        isRunning.current = false;
        setBusy(false);
      });
  }, []);
  return { isBusy, run };
}
