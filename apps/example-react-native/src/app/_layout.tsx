import { DarkTheme, DefaultTheme, ThemeProvider } from "expo-router";
import * as SplashScreen from "expo-splash-screen";
import { StatusBar } from "expo-status-bar";
import Stack from "expo-router/stack";
import { useEffect } from "react";
import { Platform, StyleSheet, View, useColorScheme } from "react-native";
import { Text } from "@/ui/Text";
import { ActionButton } from "@/ui/ActionButton";
import { AppProvider, useApp, useAppState } from "@/ui/AppProvider";
import { colors, themedStyles } from "@/ui/colors";
import { texts } from "@/ui/texts";

void SplashScreen.preventAutoHideAsync();

export default function RootLayout() {
  const scheme = useColorScheme();
  return (
    <ThemeProvider value={scheme === "dark" ? DarkTheme : DefaultTheme}>
      <StatusBar style="auto" />
      <AppProvider>
        {/* Android gives a system color as a fixed value, so the views need new ones after a change of the appearance. */}
        <Screens key={Platform.OS === "android" ? scheme : undefined} />
      </AppProvider>
    </ThemeProvider>
  );
}

function Screens() {
  const { stage } = useAppState();
  useEffect(() => {
    if (stage !== "loading") SplashScreen.hide();
  }, [stage]);
  if (stage === "loading") return null;
  if (stage === "failed") return <StartFailure />;
  return (
    <Stack>
      <Stack.Protected guard={stage === "ready"}>
        <Stack.Screen name="(tabs)" options={{ headerShown: false }} />
        <Stack.Screen name="rename" options={{ title: texts.rename, presentation: "modal" }} />
      </Stack.Protected>
      <Stack.Protected guard={stage === "signedOut"}>
        <Stack.Screen name="(signed-out)" options={{ headerShown: false }} />
      </Stack.Protected>
      <Stack.Protected guard={stage === "noDevice"}>
        <Stack.Screen name="choose-device" options={{ title: texts.chooseDevice }} />
      </Stack.Protected>
    </Stack>
  );
}

function StartFailure() {
  const { model } = useApp();
  return (
    <View style={styles.failure}>
      <Text accessibilityRole="alert" style={styles.failureText}>
        {texts.startFailed}
      </Text>
      <View style={styles.failureAction}>
        <ActionButton label={texts.tryAgain} look="filled" onPress={() => void model.start()} />
      </View>
    </View>
  );
}

const styles = themedStyles(() =>
  StyleSheet.create({
    failure: {
      backgroundColor: colors.background,
      flex: 1,
      gap: 20,
      justifyContent: "center",
      padding: 24,
    },
    failureAction: { flexDirection: "row" },
    failureText: { color: colors.text, fontSize: 17, textAlign: "center" },
  }),
);
