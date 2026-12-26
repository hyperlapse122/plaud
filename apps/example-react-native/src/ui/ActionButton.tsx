import type { SymbolViewProps } from "expo-symbols";
import { ActivityIndicator, Pressable, StyleSheet } from "react-native";
import { Text } from "@/ui/Text";
import { Glyph } from "./Glyph";
import { colors } from "./colors";

interface Props {
  readonly label: string;
  readonly icon?: SymbolViewProps["name"];
  /** `filled` is for the main action of a screen. */
  readonly look?: "filled" | "plain" | "danger";
  readonly disabled?: boolean;
  readonly isBusy?: boolean;
  onPress(): void;
}

export function ActionButton({
  label,
  icon,
  look = "plain",
  disabled = false,
  isBusy = false,
  onPress,
}: Props) {
  const color = { filled: colors.onAccent, plain: colors.accent, danger: colors.onDanger }[look];
  const backgroundColor = { filled: colors.accent, plain: colors.card, danger: colors.danger }[
    look
  ];
  const isInactive = disabled || isBusy;
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={label}
      accessibilityState={{ disabled: isInactive, busy: isBusy }}
      disabled={isInactive}
      onPress={onPress}
      style={({ pressed }) => [
        styles.button,
        { backgroundColor, opacity: isInactive ? 0.4 : pressed ? 0.7 : 1 },
      ]}
    >
      {isBusy ? (
        <ActivityIndicator color={color} />
      ) : (
        icon !== undefined && <Glyph color={color} name={icon} size={20} />
      )}
      <Text style={[styles.label, { color }]}>{label}</Text>
    </Pressable>
  );
}

const styles = StyleSheet.create({
  button: {
    alignItems: "center",
    borderCurve: "continuous",
    borderRadius: 14,
    flexDirection: "row",
    flexGrow: 1,
    gap: 8,
    justifyContent: "center",
    minHeight: 50,
    paddingHorizontal: 16,
    paddingVertical: 12,
  },
  label: { flexShrink: 1, fontSize: 17, fontWeight: "600", textAlign: "center" },
});
