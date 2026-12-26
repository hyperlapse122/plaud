import { toProblem } from "@plaud/example-core";
import { useCallback, useRef, useState } from "react";
import { Alert } from "react-native";
import { texts } from "./texts";

export function showProblem(error: unknown): void {
  const problem = toProblem(error);
  if (problem.code === "unexpected") console.warn(problem.message);
  Alert.alert(texts.problems[problem.code]);
}

/** Runs one action at a time, so a second tap does nothing, and shows what went wrong. */
export function useAction(): { isBusy: boolean; run(action: () => Promise<void>): void } {
  const [isBusy, setBusy] = useState(false);
  const running = useRef(false);
  const run = useCallback((action: () => Promise<void>) => {
    if (running.current) return;
    running.current = true;
    setBusy(true);
    action()
      .catch(showProblem)
      .finally(() => {
        running.current = false;
        setBusy(false);
      });
  }, []);
  return { isBusy, run };
}

export function confirm(
  title: string,
  message: string,
  label: string,
  onConfirm: () => void,
): void {
  Alert.alert(title, message, [
    { text: texts.cancel, style: "cancel" },
    { text: label, style: "destructive", onPress: onConfirm },
  ]);
}
