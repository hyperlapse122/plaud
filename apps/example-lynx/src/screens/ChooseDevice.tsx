import type { NearbyDevice } from "@hyperlapse122/plaud-protocol";
import { useCallback, useEffect, useState } from "@lynx-js/react";
import { confirm } from "../host/dialogs";
import { texts } from "../texts";
import { useApp, useAppState } from "../ui/AppProvider";
import { Button } from "../ui/Button";
import { Screen } from "../ui/Screen";
import { Spinner } from "../ui/Spinner";
import { ProblemText, Txt } from "../ui/Txt";
import { useAction } from "../ui/useAction";

export function ChooseDeviceScreen() {
  const { model, isSimulated, setSimulated } = useApp();
  const { nearby } = useAppState();
  const { isBusy, run } = useAction();
  const [problem, setProblem] = useState<string | null>(null);

  const search = useCallback(() => {
    setProblem(null);
    model.startSearch(({ code }) => setProblem(texts.problems[code]));
  }, [model]);
  useEffect(() => {
    search();
    return () => model.stopSearch();
  }, [model, search]);

  const choose = (device: NearbyDevice): void =>
    run(async () => {
      if (
        device.bound === false &&
        !(await confirm({
          title: texts.registerTitle,
          message: texts.registerText,
          action: texts.register,
          isDestructive: false,
        }))
      )
        return;
      try {
        await model.chooseDevice(device);
      } catch (error) {
        search();
        throw error;
      }
    });
  const signOut = (): void =>
    run(async () => {
      const isSure = await confirm({
        title: texts.signOutTitle,
        message: texts.signOutText,
        action: texts.signOut,
      });
      if (isSure) await model.signOut();
    });

  return (
    <Screen
      action={
        isSimulated
          ? { label: texts.leaveSimulator, onTap: () => run(() => setSimulated(false)) }
          : { label: texts.signOut, onTap: signOut }
      }
      title={texts.chooseDevice}
    >
      {problem === null ? (
        <view className="waiting-row">
          <Spinner />
          <Txt className="text shrinkable">{isBusy ? texts.preparing : texts.searching}</Txt>
        </view>
      ) : (
        <>
          <ProblemText>{problem}</ProblemText>
          <Button label={texts.searchAgain} look="filled" onTap={search} />
        </>
      )}
      {nearby.map((device) => (
        <Button
          icon="device"
          isDisabled={isBusy}
          key={device.id}
          label={deviceLabel(device)}
          onTap={() => choose(device)}
        />
      ))}
      <Txt className="secondary">{texts.searchHint}</Txt>
    </Screen>
  );
}

/** The last digits tell two devices apart. */
function deviceLabel({ serial, bound }: NearbyDevice): string {
  const name = `Plaud Note Pro ·· ${serial.slice(-4)}`;
  return bound === false ? `${name} (${texts.unregistered})` : name;
}
