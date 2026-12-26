import { useState } from "@lynx-js/react";
import { toProblem } from "@plaud/example-core";
import { texts } from "../texts";
import { useApp } from "../ui/AppProvider";
import { Button } from "../ui/Button";
import { Field, focusField } from "../ui/Field";
import { Screen } from "../ui/Screen";
import { Section, SwitchRow } from "../ui/Section";
import { ProblemText, Txt } from "../ui/Txt";

export function SignInScreen() {
  const { model } = useApp();
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [isPasswordShown, setPasswordShown] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const [isBusy, setBusy] = useState(false);
  const isComplete = email.trim() !== "" && password !== "";

  const signIn = async (): Promise<void> => {
    if (isBusy || !isComplete) return;
    setBusy(true);
    setProblem(null);
    try {
      await model.signIn(email.trim(), password);
    } catch (error) {
      setProblem(texts.problems[toProblem(error).code]);
      setBusy(false);
    }
  };

  return (
    <Screen hasBack title={texts.signIn}>
      <Txt className="secondary">{texts.signInNote}</Txt>
      <Field
        confirm="next"
        id="email"
        label={texts.email}
        onChange={setEmail}
        onConfirm={() => focusField("password")}
        type="email"
      />
      <Field
        confirm="go"
        id="password"
        label={texts.password}
        onChange={setPassword}
        onConfirm={() => void signIn()}
        type={isPasswordShown ? "text" : "password"}
      />
      <Section>
        <SwitchRow
          isOn={isPasswordShown}
          label={texts.showPassword}
          onChange={setPasswordShown}
        />
      </Section>
      {problem !== null && <ProblemText>{problem}</ProblemText>}
      <Button
        isBusy={isBusy}
        isDisabled={!isComplete}
        label={isBusy ? texts.signingIn : texts.signIn}
        look="filled"
        onTap={() => void signIn()}
      />
      <Txt className="secondary">{texts.signInPasswordNote}</Txt>
    </Screen>
  );
}
