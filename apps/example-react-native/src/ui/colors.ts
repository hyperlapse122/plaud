import { Color } from "expo-router";
import { Appearance, Platform } from "react-native";

const isIos = Platform.OS === "ios";
const { ios, android } = Color;

/**
 * Colors of the system, which follow light, dark and high contrast.
 * Android gives the value for the current appearance at the moment of the read, so do not keep one in a constant.
 */
export const colors = {
  get background() {
    return isIos ? ios.systemGroupedBackground : android.dynamic.surfaceContainerLow;
  },
  get card() {
    return isIos ? ios.secondarySystemGroupedBackground : android.dynamic.surface;
  },
  get text() {
    return isIos ? ios.label : android.dynamic.onSurface;
  },
  get secondaryText() {
    return isIos ? ios.secondaryLabel : android.dynamic.onSurfaceVariant;
  },
  get separator() {
    return isIos ? ios.separator : android.dynamic.outlineVariant;
  },
  get accent() {
    return isIos ? ios.systemBlue : android.dynamic.primary;
  },
  get onAccent() {
    return isIos ? "#ffffff" : android.dynamic.onPrimary;
  },
  get danger() {
    return isIos ? ios.systemRed : android.dynamic.error;
  },
  get onDanger() {
    return isIos ? "#ffffff" : android.dynamic.onError;
  },
};

/** Styles with system colors, made again for each appearance. */
export function themedStyles<Styles extends object>(create: () => Styles): Styles {
  const made = new Map<string, Styles>();
  return new Proxy({} as Styles, {
    get(_, name) {
      const scheme = Appearance.getColorScheme() ?? "light";
      const styles = made.get(scheme) ?? create();
      made.set(scheme, styles);
      return styles[name as keyof Styles];
    },
  });
}
