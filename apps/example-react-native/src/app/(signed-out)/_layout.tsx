import Stack from "expo-router/stack";
import { texts } from "@/ui/texts";

/** The first screen. Without it, the router can open another one. */
export const unstable_settings = { anchor: "welcome" };

export default function SignedOutLayout() {
  return (
    <Stack>
      <Stack.Screen name="welcome" options={{ headerShown: false, title: "" }} />
      <Stack.Screen name="sign-in" options={{ title: texts.signIn }} />
    </Stack>
  );
}
