import { useEffect, useState } from "@lynx-js/react";
import { toProblem } from "@plaud/example-core";
import { texts } from "../texts";
import { useApp, useAppState } from "../ui/AppProvider";
import { Button } from "../ui/Button";
import { Field, focusField } from "../ui/Field";
import { Screen } from "../ui/Screen";
import { ProblemText } from "../ui/Txt";

/** Names a recording, or the device without a `sessionId`. */
export function RenameScreen({ sessionId }: { readonly sessionId: number | undefined }) {
  const { model, goBack } = useApp();
  const { library, status } = useAppState();
  const recording = library.find((item) => item.sessionId === sessionId);
  const [initialName] = useState(
    () => (sessionId === undefined ? status?.name : recording?.title) ?? "",
  );
  const [name, setName] = useState(initialName);
  const [problem, setProblem] = useState<string | null>(null);
  const [isBusy, setBusy] = useState(false);
  // A recording without a title shows its date. A device always has a name.
  const isValid = sessionId !== undefined || name.trim() !== "";
  useEffect(() => focusField("name"), []);

  const save = async (): Promise<void> => {
    if (isBusy || !isValid) return;
    setBusy(true);
    setProblem(null);
    try {
      if (sessionId === undefined) await model.connected().rename(name.trim());
      else await model.rename(sessionId, name);
      goBack();
    } catch (error) {
      setProblem(texts.problems[toProblem(error).code]);
      setBusy(false);
    }
  };

  return (
    <Screen hasBack title={texts.rename}>
      <Field
        confirm="done"
        id="name"
        initialValue={initialName}
        label={sessionId === undefined ? texts.newDeviceName : texts.newTitle}
        onChange={setName}
        onConfirm={() => void save()}
      />
      {problem !== null && <ProblemText>{problem}</ProblemText>}
      <Button
        isBusy={isBusy}
        isDisabled={!isValid}
        label={texts.save}
        look="filled"
        onTap={() => void save()}
      />
    </Screen>
  );
}
