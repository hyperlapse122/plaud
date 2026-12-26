import { NativeTabs } from "expo-router/native-tabs";
import { texts } from "@/ui/texts";

/** The first screen. Without it, the router can open another one. */
export const unstable_settings = { anchor: "(recordings)" };

export default function TabsLayout() {
  return (
    <NativeTabs>
      <NativeTabs.Trigger name="(recordings)">
        <NativeTabs.Trigger.Icon sf="waveform" md="graphic_eq" />
        <NativeTabs.Trigger.Label>{texts.recordings}</NativeTabs.Trigger.Label>
      </NativeTabs.Trigger>
      <NativeTabs.Trigger name="(device)">
        <NativeTabs.Trigger.Icon sf="recordingtape" md="mic" />
        <NativeTabs.Trigger.Label>{texts.device}</NativeTabs.Trigger.Label>
      </NativeTabs.Trigger>
      <NativeTabs.Trigger name="(settings)">
        <NativeTabs.Trigger.Icon sf="gearshape" md="settings" />
        <NativeTabs.Trigger.Label>{texts.settings}</NativeTabs.Trigger.Label>
      </NativeTabs.Trigger>
    </NativeTabs>
  );
}
