import { useRouter } from "expo-router";
import { SymbolView } from "expo-symbols";
import { Platform, ScrollView, StyleSheet, View } from "react-native";
import { Text } from "@/ui/Text";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { ActionButton } from "@/ui/ActionButton";
import { useApp } from "@/ui/AppProvider";
import { colors, themedStyles } from "@/ui/colors";
import { texts } from "@/ui/texts";

export default function WelcomeScreen() {
  const { setSimulated } = useApp();
  const router = useRouter();
  const { top, bottom } = useSafeAreaInsets();
  return (
    <ScrollView
      contentContainerStyle={[styles.content, { paddingTop: top + 24, paddingBottom: bottom + 24 }]}
      style={styles.screen}
    >
      <View style={styles.intro}>
        <SymbolView
          name={{ ios: "waveform", android: "graphic_eq" }}
          size={56}
          tintColor={colors.accent}
        />
        <Text accessibilityRole="header" style={styles.title}>
          {texts.welcomeTitle}
        </Text>
        <Text style={styles.text}>{texts.welcomeText}</Text>
        {Platform.OS === "ios" && <Text style={styles.text}>{texts.backupNote}</Text>}
      </View>
      <View style={styles.actions}>
        <ActionButton label={texts.signIn} look="filled" onPress={() => router.push("/sign-in")} />
        <ActionButton label={texts.trySimulator} onPress={() => setSimulated(true)} />
      </View>
    </ScrollView>
  );
}

const styles = themedStyles(() =>
  StyleSheet.create({
    actions: { gap: 12 },
    content: { flexGrow: 1, gap: 32, justifyContent: "space-between", paddingHorizontal: 24 },
    intro: { flexGrow: 1, gap: 16, justifyContent: "center" },
    screen: { backgroundColor: colors.background },
    text: { color: colors.secondaryText, fontSize: 17, lineHeight: 25 },
    title: { color: colors.text, fontSize: 32, fontWeight: "700" },
  }),
);
