import Stack from "expo-router/stack";
import { texts } from "@/ui/texts";

/** The first screen. Without it, the router can open another one. */
export const unstable_settings = { anchor: "index" };

export default function RecordingsLayout() {
  return (
    <Stack>
      <Stack.Screen name="index" options={{ title: texts.recordings, headerLargeTitle: true }} />
      <Stack.Screen name="recording/[id]" options={{ title: texts.recordingTitle }} />
    </Stack>
  );
}
