import Stack from "expo-router/stack";
import { FlatList, Pressable, StyleSheet, View } from "react-native";
import { Text } from "@/ui/Text";
import { useApp, useAppState } from "@/ui/AppProvider";
import { colors, themedStyles } from "@/ui/colors";
import { lengthText, recordingDate, recordingTime } from "@/ui/format";
import { texts } from "@/ui/texts";
import { confirm, useAction } from "@/ui/useAction";

export default function TrashScreen() {
  const { model } = useApp();
  const { library } = useAppState();
  const { isBusy, run } = useAction();
  const trashed = library.filter((recording) => recording.state === "trashed").reverse();
  const empty = (): void =>
    confirm(texts.emptyTrashTitle(trashed.length), texts.emptyTrashText, texts.delete, () =>
      run(() => model.emptyTrash()),
    );

  return (
    <>
      <Stack.Toolbar placement="right">
        <Stack.Toolbar.Button hidden={trashed.length === 0} onPress={empty}>
          {texts.emptyTrash}
        </Stack.Toolbar.Button>
      </Stack.Toolbar>
      <FlatList
        contentInsetAdjustmentBehavior="automatic"
        data={trashed}
        keyExtractor={(recording) => String(recording.sessionId)}
        ListEmptyComponent={<Text style={styles.empty}>{texts.trashEmpty}</Text>}
        ListHeaderComponent={
          trashed.length > 0 ? <Text style={styles.note}>{texts.trashNote}</Text> : undefined
        }
        renderItem={({ item }) => {
          const { sessionId, title } = item;
          const date = recordingDate(sessionId);
          const name = title ?? date;
          return (
            <View style={styles.row}>
              <View style={styles.main}>
                <Text numberOfLines={2} style={styles.title}>
                  {name}
                </Text>
                <Text style={styles.secondary}>
                  {title !== null && `${date} · `}
                  {recordingTime(sessionId)} · {lengthText(item.size, item)}
                </Text>
              </View>
              <Pressable
                accessibilityLabel={`${texts.restore}, ${name}`}
                accessibilityRole="button"
                disabled={isBusy}
                onPress={() => run(() => model.restore(sessionId))}
                style={styles.restore}
              >
                <Text style={styles.restoreLabel}>{texts.restore}</Text>
              </Pressable>
            </View>
          );
        }}
        style={styles.list}
      />
    </>
  );
}

const styles = themedStyles(() =>
  StyleSheet.create({
    empty: { color: colors.secondaryText, fontSize: 17, padding: 32, textAlign: "center" },
    list: { backgroundColor: colors.background },
    main: { flex: 1, gap: 3 },
    note: { color: colors.secondaryText, fontSize: 15, padding: 20 },
    restore: { justifyContent: "center", minHeight: 48, paddingHorizontal: 8 },
    restoreLabel: { color: colors.accent, fontSize: 17 },
    row: {
      alignItems: "center",
      backgroundColor: colors.card,
      borderBottomColor: colors.separator,
      borderBottomWidth: StyleSheet.hairlineWidth,
      flexDirection: "row",
      gap: 12,
      minHeight: 64,
      paddingHorizontal: 20,
      paddingVertical: 8,
    },
    secondary: { color: colors.secondaryText, fontSize: 15 },
    title: { color: colors.text, fontSize: 17, fontWeight: "500" },
  }),
);
