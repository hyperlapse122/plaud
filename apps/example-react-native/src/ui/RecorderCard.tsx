import { clock, linkProblem, linkText, recordedMs } from "@plaud/example-core";
import * as Haptics from "expo-haptics";
import { useEffect, useState } from "react";
import { StyleSheet, View } from "react-native";
import { Text } from "@/ui/Text";
import { ActionButton } from "./ActionButton";
import { useApp, useAppState } from "./AppProvider";
import { colors, themedStyles } from "./colors";
import { texts } from "./texts";
import { useAction } from "./useAction";

/** Connection and recorder at the top of the list. */
export function RecorderCard() {
  const { model, isSimulated } = useApp();
  const { link, status, recorder } = useAppState();
  const { isBusy, run } = useAction();
  const command = (action: () => Promise<void>): void =>
    run(async () => {
      await action();
      void Haptics.selectionAsync();
    });
  const problem = linkProblem(link, texts);
  const isWaiting = link.phase === "off" || link.phase === "waiting";

  return (
    <View style={styles.card}>
      <Text style={styles.name}>{status?.name ?? "Plaud Note Pro"}</Text>
      <Text accessibilityLiveRegion="polite" style={styles.secondary}>
        {[
          linkText(link, texts),
          status?.battery && `${status.battery.level}%`,
          isSimulated && texts.simulated,
        ]
          .filter(Boolean)
          .join(" · ")}
      </Text>
      {problem !== null && <Text style={styles.secondary}>{problem}</Text>}
      {isWaiting && (
        <ActionButton
          label={link.phase === "off" ? texts.connect : texts.retry}
          look="filled"
          onPress={() => (link.phase === "off" ? model.connect() : model.wake())}
        />
      )}
      {link.phase === "connected" && recorder.phase === "idle" && (
        <ActionButton
          icon={{ ios: "record.circle", android: "radio_button_checked" }}
          isBusy={isBusy}
          label={texts.record}
          look="danger"
          onPress={() => command(() => model.connected().startRecording())}
        />
      )}
      {recorder.phase !== "idle" && (
        <>
          <RecordedTime />
          <View style={styles.buttons}>
            {recorder.phase === "recording" ? (
              <ActionButton
                disabled={isBusy}
                icon={{ ios: "pause.fill", android: "pause" }}
                label={texts.pause}
                onPress={() => command(() => model.connected().pauseRecording())}
              />
            ) : (
              <ActionButton
                disabled={isBusy}
                icon={{ ios: "record.circle", android: "radio_button_checked" }}
                label={texts.resume}
                onPress={() => command(() => model.connected().resumeRecording())}
              />
            )}
            <ActionButton
              disabled={isBusy}
              icon={{ ios: "stop.fill", android: "stop" }}
              label={texts.stop}
              look="danger"
              onPress={() => command(() => model.connected().stopRecording())}
            />
          </View>
        </>
      )}
    </View>
  );
}

function RecordedTime() {
  const { recorder } = useAppState();
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    setNow(Date.now());
    if (recorder.phase !== "recording") return;
    const timer = setInterval(() => setNow(Date.now()), 500);
    return () => clearInterval(timer);
  }, [recorder]);
  return (
    <View>
      <Text style={styles.time}>{clock(recordedMs(recorder, now) / 1000)}</Text>
      <Text style={styles.secondary}>
        {recorder.phase === "paused" ? texts.paused : texts.recording}
      </Text>
    </View>
  );
}

const styles = themedStyles(() =>
  StyleSheet.create({
    buttons: { flexDirection: "row", flexWrap: "wrap", gap: 12 },
    card: {
      backgroundColor: colors.card,
      borderCurve: "continuous",
      borderRadius: 20,
      gap: 12,
      marginBottom: 16,
      marginHorizontal: 16,
      marginTop: 8,
      padding: 16,
    },
    name: { color: colors.text, fontSize: 20, fontWeight: "600" },
    secondary: { color: colors.secondaryText, fontSize: 15 },
    time: { color: colors.text, fontSize: 40, fontVariant: ["tabular-nums"], fontWeight: "300" },
  }),
);
