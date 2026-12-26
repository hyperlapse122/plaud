import {
  type RecordingItem,
  fileSize,
  missingRecordings,
  percent,
  recordingList,
} from "@plaud/example-core";
import { useLocalSearchParams, useRouter } from "expo-router";
import * as Sharing from "expo-sharing";
import Stack from "expo-router/stack";
import { ScrollView, StyleSheet, View } from "react-native";
import { Text } from "@/ui/Text";
import { ActionButton } from "@/ui/ActionButton";
import { useApp, useAppState } from "@/ui/AppProvider";
import { Player } from "@/ui/Player";
import { colors, themedStyles } from "@/ui/colors";
import { lengthText, recordingDate, recordingTime } from "@/ui/format";
import { texts } from "@/ui/texts";
import { confirm, showProblem, useAction } from "@/ui/useAction";

export default function RecordingScreen() {
  const sessionId = Number(useLocalSearchParams<{ id: string }>().id);
  const { onDevice, library } = useAppState();
  const item = recordingList(onDevice, library).find(
    (recording) => recording.sessionId === sessionId,
  );
  if (item) return <Details item={item} />;
  return (
    <View style={[styles.screen, styles.gone]}>
      <Text style={styles.title}>{texts.goneTitle}</Text>
    </View>
  );
}

function Details({ item }: { item: RecordingItem }) {
  const { sessionId, copy, onDevice, size } = item;
  const { model, fileUri } = useApp();
  const { link, transfer, failures, recorder, onDevice: deviceList, library } = useAppState();
  const router = useRouter();
  const { isBusy, run } = useAction();
  const title = item.title ?? recordingDate(sessionId);
  const isDownloading = transfer?.sessionId === sessionId;
  const uri = copy?.audio ? fileUri(copy.audio) : null;
  const failure =
    failures.get(sessionId) ?? (copy !== null && uri === null ? "notPlayable" : undefined);
  const canDownload =
    onDevice && (uri === null || missingRecordings(deviceList, library).includes(sessionId));

  const deleteFromDevice = (): void =>
    confirm(
      texts.deleteFromDeviceTitle,
      copy === null
        ? texts.deleteWithoutCopy
        : uri === null
          ? texts.deleteUnplayable
          : texts.deleteWithCopy,
      texts.delete,
      () => run(() => model.deleteFromDevice([sessionId], { withoutCopy: uri === null })),
    );

  return (
    <>
      <Stack.Title>{title}</Stack.Title>
      <ScrollView
        contentContainerStyle={styles.content}
        contentInsetAdjustmentBehavior="automatic"
        style={styles.screen}
      >
        <Text style={styles.title}>{title}</Text>
        {uri !== null && copy?.seconds !== undefined && (
          <Player key={uri} seconds={copy.seconds} title={title} uri={uri} />
        )}
        {failure !== undefined && <Text style={styles.secondary}>{texts.problems[failure]}</Text>}
        {canDownload && (
          <ActionButton
            disabled={link.phase !== "connected" || recorder.phase !== "idle"}
            icon={{ ios: "arrow.down.circle", android: "download" }}
            isBusy={isDownloading}
            label={
              isDownloading
                ? texts.downloading(percent(transfer.bytes, transfer.size))
                : texts.downloadOne
            }
            look="filled"
            onPress={() => void model.startDownload([sessionId]).catch(showProblem)}
          />
        )}
        <View style={styles.card}>
          <Fact
            name={texts.recorded}
            value={`${recordingDate(sessionId)} ${recordingTime(sessionId)}`}
          />
          <Fact name={texts.length} value={lengthText(size, copy)} />
          <Fact name={texts.size} value={fileSize(size)} />
          <Fact
            name={texts.copies}
            value={copy === null ? texts.copyDevice : onDevice ? texts.copyBoth : texts.copyPhone}
          />
        </View>
        {copy !== null && (
          <View style={styles.buttons}>
            <ActionButton
              icon={{ ios: "pencil", android: "edit" }}
              label={texts.rename}
              onPress={() => router.push({ pathname: "/rename", params: { sessionId } })}
            />
            <ActionButton
              disabled={uri === null}
              icon={{ ios: "square.and.arrow.up", android: "share" }}
              label={texts.share}
              onPress={() =>
                uri !== null &&
                run(() =>
                  Sharing.shareAsync(uri, { mimeType: "audio/ogg", UTI: "org.xiph.ogg-audio" }),
                )
              }
            />
          </View>
        )}
        {copy !== null && (
          <ActionButton
            disabled={isBusy}
            icon={{ ios: "trash", android: "delete" }}
            label={texts.moveToTrash}
            onPress={() =>
              run(async () => {
                await model.moveToTrash(sessionId);
                router.back();
              })
            }
          />
        )}
        {onDevice && (
          <ActionButton
            disabled={
              isBusy || link.phase !== "connected" || recorder.phase !== "idle" || isDownloading
            }
            icon={{ ios: "minus.circle", android: "do_not_disturb_on" }}
            label={texts.deleteFromDevice}
            onPress={deleteFromDevice}
          />
        )}
      </ScrollView>
    </>
  );
}

function Fact({ name, value }: { name: string; value: string }) {
  return (
    <View accessible style={styles.fact}>
      <Text style={styles.secondary}>{name}</Text>
      <Text selectable style={styles.value}>
        {value}
      </Text>
    </View>
  );
}

const styles = themedStyles(() =>
  StyleSheet.create({
    buttons: { flexDirection: "row", flexWrap: "wrap", gap: 12 },
    card: {
      backgroundColor: colors.card,
      borderCurve: "continuous",
      borderRadius: 20,
      paddingHorizontal: 16,
      paddingVertical: 4,
    },
    content: { gap: 16, padding: 16 },
    fact: {
      flexDirection: "row",
      flexWrap: "wrap",
      gap: 8,
      justifyContent: "space-between",
      paddingVertical: 11,
    },
    gone: { alignItems: "center", justifyContent: "center", padding: 32 },
    screen: { backgroundColor: colors.background, flex: 1 },
    secondary: { color: colors.secondaryText, fontSize: 16 },
    title: { color: colors.text, fontSize: 24, fontWeight: "700" },
    value: { color: colors.text, flexShrink: 1, fontSize: 16 },
  }),
);
