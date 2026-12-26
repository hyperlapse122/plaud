import { type RecordingItem } from "@plaud/example-core";
import { SymbolView } from "expo-symbols";
import { memo } from "react";
import { Pressable, StyleSheet, View } from "react-native";
import { Text } from "@/ui/Text";
import { colors, themedStyles } from "./colors";
import { lengthText, recordingDate, recordingTime } from "./format";
import { texts } from "./texts";

interface Props {
  readonly item: RecordingItem;
  /** What happens with the recording now, or null. */
  readonly note: string | null;
  onOpen(sessionId: number): void;
}

export const RecordingRow = memo(function RecordingRow({ item, note, onOpen }: Props) {
  const { sessionId, size, title, copy } = item;
  const date = recordingDate(sessionId);
  const details = [title === null ? null : date, recordingTime(sessionId), lengthText(size, copy)];
  return (
    <Pressable
      accessibilityRole="button"
      onPress={() => onOpen(sessionId)}
      style={({ pressed }) => [styles.row, pressed && styles.pressed]}
    >
      <View style={styles.main}>
        <Text numberOfLines={2} style={styles.title}>
          {title ?? date}
        </Text>
        <Text style={styles.secondary}>{details.filter(Boolean).join(" · ")}</Text>
        {note !== null && <Text style={styles.secondary}>{note}</Text>}
      </View>
      <SymbolView
        name={
          copy === null
            ? { ios: "arrow.down.circle", android: "download" }
            : { ios: "chevron.right", android: "chevron_right" }
        }
        size={copy === null ? 22 : 14}
        tintColor={copy === null ? colors.accent : colors.secondaryText}
      />
    </Pressable>
  );
});

/** Used when the row has nothing newer to say. */
export function placeNote(item: RecordingItem): string | null {
  return item.copy === null ? texts.onDeviceOnly : null;
}

const styles = themedStyles(() =>
  StyleSheet.create({
    main: { flex: 1, gap: 3 },
    pressed: { opacity: 0.6 },
    row: {
      alignItems: "center",
      backgroundColor: colors.card,
      borderBottomColor: colors.separator,
      borderBottomWidth: StyleSheet.hairlineWidth,
      flexDirection: "row",
      gap: 12,
      minHeight: 64,
      paddingHorizontal: 20,
      paddingVertical: 12,
    },
    secondary: { color: colors.secondaryText, fontSize: 15 },
    title: { color: colors.text, fontSize: 17, fontWeight: "500" },
  }),
);
