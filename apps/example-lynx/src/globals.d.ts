import type { PlaudBleModule } from "@hyperlapse122/plaud-lynx";
import type { HostModule, PhoneSettings } from "./host/host";

declare global {
  const __RESPONSE_KEY__: string | undefined;
}

declare module "@lynx-js/react" {
  interface GlobalProps extends PhoneSettings {}
}

declare module "@lynx-js/types" {
  interface Lynx {
    /** Part of the engine since version 2.4, but not of the types. */
    accessibilityAnnounce(params: { content: string }, callback: () => void): void;
  }
  interface GlobalProps extends PhoneSettings {}
  interface NativeModules {
    PlaudBle?: PlaudBleModule;
    PlaudExample: HostModule;
  }
}
