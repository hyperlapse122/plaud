import Stack from "expo-router/stack";
import { texts } from "@/ui/texts";

/** The first screen. Without it, the router can open another one. */
export const unstable_settings = { anchor: "settings" };

export default function SettingsLayout() {
  return (
    <Stack>
      <Stack.Screen name="settings" options={{ title: texts.settings }} />
      <Stack.Screen name="trash" options={{ title: texts.trash }} />
    </Stack>
  );
}
