import { toProblem } from "@plaud/example-core";
import { useLocalSearchParams, useRouter } from "expo-router";
import { useState } from "react";
import { ScrollView, StyleSheet, TextInput } from "react-native";
import { Text } from "@/ui/Text";
import { ActionButton } from "@/ui/ActionButton";
import { useApp, useAppState } from "@/ui/AppProvider";
import { colors, themedStyles } from "@/ui/colors";
import { texts } from "@/ui/texts";

/** Names a recording when `sessionId` is given, and the device otherwise. */
export default function RenameScreen() {
  const { sessionId } = useLocalSearchParams<{ sessionId?: string }>();
  const { model } = useApp();
  const { library, status } = useAppState();
  const router = useRouter();
  const recording = library.find((item) => String(item.sessionId) === sessionId);
  const [name, setName] = useState(
    () => (sessionId === undefined ? status?.name : recording?.title) ?? "",
  );
  const [problem, setProblem] = useState<string | null>(null);
  const [isBusy, setBusy] = useState(false);
  const label = sessionId === undefined ? texts.newDeviceName : texts.newTitle;
  // A recording without a title shows its date. A device always has a name.
  const isValid = sessionId !== undefined || name.trim() !== "";

  const save = async (): Promise<void> => {
    if (isBusy || !isValid) return;
    setBusy(true);
    setProblem(null);
    try {
      if (sessionId === undefined) await model.connected().rename(name.trim());
      else await model.rename(Number(sessionId), name);
      router.back();
    } catch (error) {
      setProblem(texts.problems[toProblem(error).code]);
      setBusy(false);
    }
  };

  return (
    <ScrollView
      contentContainerStyle={styles.content}
      contentInsetAdjustmentBehavior="automatic"
      keyboardShouldPersistTaps="handled"
      style={styles.screen}
    >
      <Text style={styles.label}>{label}</Text>
      <TextInput
        accessibilityLabel={label}
        autoFocus
        clearButtonMode="while-editing"
        onChangeText={setName}
        onSubmitEditing={() => void save()}
        returnKeyType="done"
        style={styles.input}
        value={name}
      />
      {problem !== null && (
        <Text accessibilityRole="alert" style={styles.problem}>
          {problem}
        </Text>
      )}
      <ActionButton
        disabled={!isValid}
        isBusy={isBusy}
        label={texts.save}
        look="filled"
        onPress={() => void save()}
      />
      <ActionButton label={texts.cancel} onPress={() => router.back()} />
    </ScrollView>
  );
}

const styles = themedStyles(() =>
  StyleSheet.create({
    content: { gap: 12, padding: 20 },
    input: {
      backgroundColor: colors.card,
      borderColor: colors.separator,
      borderCurve: "continuous",
      borderRadius: 12,
      borderWidth: 1,
      color: colors.text,
      fontSize: 17,
      minHeight: 50,
      paddingHorizontal: 14,
    },
    label: { color: colors.text, fontSize: 15, fontWeight: "500" },
    problem: { color: colors.danger, fontSize: 15 },
    screen: { backgroundColor: colors.background },
  }),
);
