import Stack from "expo-router/stack";
import { texts } from "@/ui/texts";

export default function DeviceLayout() {
  return (
    <Stack>
      <Stack.Screen name="device" options={{ title: texts.device }} />
    </Stack>
  );
}
