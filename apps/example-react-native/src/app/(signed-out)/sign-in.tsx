import { toProblem } from "@plaud/example-core";
import { type ComponentRef, useRef, useState } from "react";
import {
  KeyboardAvoidingView,
  Platform,
  ScrollView,
  StyleSheet,
  Switch,
  TextInput,
  View,
} from "react-native";
import { Text } from "@/ui/Text";
import { ActionButton } from "@/ui/ActionButton";
import { useApp } from "@/ui/AppProvider";
import { colors, themedStyles } from "@/ui/colors";
import { texts } from "@/ui/texts";

export default function SignInScreen() {
  const { model } = useApp();
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [isPasswordShown, setPasswordShown] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const [isBusy, setBusy] = useState(false);
  const passwordInput = useRef<ComponentRef<typeof TextInput>>(null);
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
    <KeyboardAvoidingView
      behavior={Platform.OS === "ios" ? "padding" : undefined}
      style={styles.screen}
    >
      <ScrollView
        contentContainerStyle={styles.content}
        contentInsetAdjustmentBehavior="automatic"
        keyboardShouldPersistTaps="handled"
      >
        <Text style={styles.note}>{texts.signInNote}</Text>
        <View style={styles.field}>
          <Text style={styles.label}>{texts.email}</Text>
          <TextInput
            accessibilityLabel={texts.email}
            autoCapitalize="none"
            autoComplete="email"
            autoCorrect={false}
            keyboardType="email-address"
            onChangeText={setEmail}
            onSubmitEditing={() => passwordInput.current?.focus()}
            returnKeyType="next"
            style={styles.input}
            textContentType="username"
            value={email}
          />
        </View>
        <View style={styles.field}>
          <Text style={styles.label}>{texts.password}</Text>
          <TextInput
            accessibilityLabel={texts.password}
            autoCapitalize="none"
            autoComplete="current-password"
            autoCorrect={false}
            onChangeText={setPassword}
            onSubmitEditing={() => void signIn()}
            ref={passwordInput}
            returnKeyType="go"
            secureTextEntry={!isPasswordShown}
            style={styles.input}
            textContentType="password"
            value={password}
          />
        </View>
        <View style={styles.show}>
          <Text style={styles.label}>{texts.showPassword}</Text>
          <Switch
            accessibilityLabel={texts.showPassword}
            onValueChange={setPasswordShown}
            value={isPasswordShown}
          />
        </View>
        {problem !== null && (
          <Text
            accessibilityLiveRegion="assertive"
            accessibilityRole="alert"
            style={styles.problem}
          >
            {problem}
          </Text>
        )}
        <ActionButton
          disabled={!isComplete}
          isBusy={isBusy}
          label={isBusy ? texts.signingIn : texts.signIn}
          look="filled"
          onPress={() => void signIn()}
        />
        <Text style={styles.note}>{texts.signInPasswordNote}</Text>
      </ScrollView>
    </KeyboardAvoidingView>
  );
}

const styles = themedStyles(() =>
  StyleSheet.create({
    content: { gap: 20, padding: 20 },
    field: { gap: 8 },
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
    label: { color: colors.text, flexShrink: 1, fontSize: 15, fontWeight: "500" },
    note: { color: colors.secondaryText, fontSize: 15, lineHeight: 22 },
    problem: { color: colors.danger, fontSize: 15 },
    screen: { backgroundColor: colors.background, flex: 1 },
    show: { alignItems: "center", flexDirection: "row", justifyContent: "space-between" },
  }),
);
