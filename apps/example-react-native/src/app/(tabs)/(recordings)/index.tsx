import { type RecordingItem, missingRecordings, percent, recordingList } from "@plaud/example-core";
import { useRouter } from "expo-router";
import Stack from "expo-router/stack";
import { useCallback, useMemo, useState } from "react";
import { FlatList, RefreshControl, StyleSheet, View } from "react-native";
import { Text } from "@/ui/Text";
import { useApp, useAppState } from "@/ui/AppProvider";
import { RecorderCard } from "@/ui/RecorderCard";
import { RecordingRow, placeNote } from "@/ui/RecordingRow";
import { colors, themedStyles } from "@/ui/colors";
import { texts } from "@/ui/texts";
import { showProblem } from "@/ui/useAction";

export default function RecordingsScreen() {
  const { model } = useApp();
  const { onDevice, listProblem, library, transfer, failures, link, recorder } = useAppState();
  const router = useRouter();
  const [isRefreshing, setRefreshing] = useState(false);
  const items = useMemo(() => recordingList(onDevice, library), [onDevice, library]);
  const isConnected = link.phase === "connected";
  const connectedNote = listProblem === null ? texts.noRecordingsHint : texts.problems[listProblem];
  const emptyNote = isConnected ? connectedNote : texts.noRecordingsOffline;
  const canDownload =
    isConnected && recorder.phase === "idle" && missingRecordings(onDevice, library).length > 0;

  const open = useCallback(
    (sessionId: number) => router.push({ pathname: "/recording/[id]", params: { id: sessionId } }),
    [router],
  );
  const refresh = (): void => {
    setRefreshing(true);
    model
      .refresh()
      .catch(showProblem)
      .finally(() => setRefreshing(false));
  };
  const noteFor = (item: RecordingItem): string | null => {
    if (transfer?.sessionId === item.sessionId)
      return texts.downloading(percent(transfer.bytes, transfer.size));
    const failure = failures.get(item.sessionId);
    return failure === undefined ? placeNote(item) : texts.problems[failure];
  };

  return (
    <>
      <FlatList
        contentInsetAdjustmentBehavior="automatic"
        data={items}
        keyExtractor={(item) => String(item.sessionId)}
        ListEmptyComponent={
          <View style={styles.empty}>
            <Text style={styles.emptyTitle}>
              {isConnected && listProblem !== null ? texts.noList : texts.noRecordings}
            </Text>
            <Text style={styles.emptyText}>{emptyNote}</Text>
          </View>
        }
        ListHeaderComponent={<RecorderCard />}
        refreshControl={
          isConnected ? <RefreshControl onRefresh={refresh} refreshing={isRefreshing} /> : undefined
        }
        renderItem={({ item }) => <RecordingRow item={item} note={noteFor(item)} onOpen={open} />}
        style={styles.list}
      />
      <Stack.Toolbar placement="right">
        <Stack.Toolbar.Button hidden={transfer === null} onPress={() => model.cancelDownload()}>
          {texts.stopDownload}
        </Stack.Toolbar.Button>
        <Stack.Toolbar.Button
          hidden={transfer !== null || !canDownload}
          onPress={() => void model.startDownload().catch(showProblem)}
        >
          {texts.downloadAll}
        </Stack.Toolbar.Button>
      </Stack.Toolbar>
    </>
  );
}

const styles = themedStyles(() =>
  StyleSheet.create({
    empty: { alignItems: "center", gap: 8, padding: 32 },
    emptyText: { color: colors.secondaryText, fontSize: 15, textAlign: "center" },
    emptyTitle: { color: colors.text, fontSize: 20, fontWeight: "600", textAlign: "center" },
    list: { backgroundColor: colors.background },
  }),
);
