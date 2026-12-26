import type { NearbyDevice } from "@hyperlapse122/plaud-protocol";
import Stack from "expo-router/stack";
import { useCallback, useEffect, useState } from "react";
import { ActivityIndicator, Alert, ScrollView, StyleSheet, View } from "react-native";
import { Text } from "@/ui/Text";
import { ActionButton } from "@/ui/ActionButton";
import { useApp, useAppState } from "@/ui/AppProvider";
import { colors, themedStyles } from "@/ui/colors";
import { texts } from "@/ui/texts";
import { confirm, useAction } from "@/ui/useAction";

export default function ChooseDeviceScreen() {
  const { model } = useApp();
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
      try {
        await model.chooseDevice(device);
      } catch (error) {
        search();
        throw error;
      }
    });
  const select = (device: NearbyDevice): void => {
    if (device.bound !== false) return choose(device);
    Alert.alert(texts.registerTitle, texts.registerText, [
      { text: texts.cancel, style: "cancel" },
      { text: texts.register, onPress: () => choose(device) },
    ]);
  };

  return (
    <>
      <Stack.Toolbar placement="right">
        <Stack.Toolbar.Button
          onPress={() =>
            confirm(texts.signOutTitle, texts.signOutText, texts.signOut, () =>
              run(() => model.signOut()),
            )
          }
        >
          {texts.signOut}
        </Stack.Toolbar.Button>
      </Stack.Toolbar>
      <ScrollView
        contentContainerStyle={styles.content}
        contentInsetAdjustmentBehavior="automatic"
        style={styles.screen}
      >
        {problem === null ? (
          <View accessibilityLiveRegion="polite" style={styles.searching}>
            <ActivityIndicator />
            <Text style={styles.text}>{isBusy ? texts.preparing : texts.searching}</Text>
          </View>
        ) : (
          <>
            <Text accessibilityRole="alert" style={styles.text}>
              {problem}
            </Text>
            <ActionButton label={texts.searchAgain} look="filled" onPress={search} />
          </>
        )}
        {nearby.map((device) => (
          <ActionButton
            disabled={isBusy}
            icon={{ ios: "recordingtape", android: "mic" }}
            key={device.id}
            label={deviceLabel(device)}
            onPress={() => select(device)}
          />
        ))}
        <Text style={styles.hint}>{texts.searchHint}</Text>
      </ScrollView>
    </>
  );
}

/** The last digits tell two devices apart. */
function deviceLabel({ serial, bound }: NearbyDevice): string {
  const name = `Plaud Note Pro ·· ${serial.slice(-4)}`;
  return bound === false ? `${name} (${texts.unregistered})` : name;
}

const styles = themedStyles(() =>
  StyleSheet.create({
    content: { gap: 16, padding: 20 },
    hint: { color: colors.secondaryText, fontSize: 15, lineHeight: 22 },
    screen: { backgroundColor: colors.background },
    searching: { alignItems: "center", flexDirection: "row", gap: 12 },
    text: { color: colors.text, flexShrink: 1, fontSize: 17 },
  }),
);
