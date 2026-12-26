import { clock } from "@plaud/example-core";
import { Host, Slider } from "@expo/ui";
import { setAudioModeAsync, useAudioPlayer, useAudioPlayerStatus } from "expo-audio";
import type { SymbolViewProps } from "expo-symbols";
import { useEffect, useState } from "react";
import { Pressable, StyleSheet, View } from "react-native";
import { Text } from "@/ui/Text";
import { Glyph } from "./Glyph";
import { colors, themedStyles } from "./colors";
import { texts } from "./texts";
import { showProblem } from "./useAction";

const SKIP_SECONDS = 15;
const SPEEDS = [1, 1.25, 1.5, 2] as const;

interface Props {
  readonly uri: string;
  readonly title: string;
  /** From the file, because the players of the phones do not report it right for these files. */
  readonly seconds: number;
}

export function Player({ uri, title, seconds }: Props) {
  const player = useAudioPlayer({ uri }, { updateInterval: 250 });
  const status = useAudioPlayerStatus(player);
  const [speed, setSpeed] = useState<number>(SPEEDS[0]);
  const position = Math.min(status.currentTime, seconds);

  useEffect(() => {
    void setAudioModeAsync({
      playsInSilentMode: true,
      shouldPlayInBackground: true,
      interruptionMode: "doNotMix",
    });
  }, []);

  const seek = (target: number): void => {
    player.seekTo(Math.max(0, Math.min(target, seconds))).catch(showProblem);
  };
  const toggle = (): void => {
    if (status.playing) return player.pause();
    if (status.didJustFinish || position >= seconds - 0.3) seek(0);
    player.setActiveForLockScreen(true, { title });
    player.play();
  };
  const changeSpeed = (): void => {
    const next =
      SPEEDS[(SPEEDS.findIndex((value) => value === speed) + 1) % SPEEDS.length] ?? SPEEDS[0];
    player.setPlaybackRate(next);
    setSpeed(next);
  };

  return (
    <View style={styles.player}>
      <Host
        accessibilityLabel={texts.position}
        matchContents={{ vertical: true }}
        style={styles.slider}
      >
        <Slider max={Math.max(seconds, 1)} min={0} onValueChange={seek} value={position} />
      </Host>
      <View style={styles.times}>
        <Text style={styles.time}>{clock(position)}</Text>
        <Text style={styles.time}>{clock(seconds)}</Text>
      </View>
      <View style={styles.controls}>
        <View style={styles.side} />
        <IconButton
          icon={{ ios: "gobackward.15", android: "replay" }}
          label={texts.back15}
          onPress={() => seek(position - SKIP_SECONDS)}
        />
        <IconButton
          icon={
            status.playing
              ? { ios: "pause.circle.fill", android: "pause_circle" }
              : { ios: "play.circle.fill", android: "play_circle" }
          }
          label={status.playing ? texts.pause : texts.play}
          onPress={toggle}
          size={64}
        />
        <IconButton
          icon={{ ios: "goforward.15", android: "forward_media" }}
          label={texts.forward15}
          onPress={() => seek(position + SKIP_SECONDS)}
        />
        <Pressable
          accessibilityLabel={`${texts.speed} ${speed}`}
          accessibilityRole="button"
          onPress={changeSpeed}
          style={styles.side}
        >
          <Text style={styles.speed}>{speed}×</Text>
        </Pressable>
      </View>
    </View>
  );
}

function IconButton({
  icon,
  label,
  size = 32,
  onPress,
}: {
  icon: SymbolViewProps["name"];
  label: string;
  size?: number;
  onPress(): void;
}) {
  return (
    <Pressable
      accessibilityLabel={label}
      accessibilityRole="button"
      onPress={onPress}
      style={styles.icon}
    >
      <Glyph color={colors.accent} name={icon} size={size} />
    </Pressable>
  );
}

const styles = themedStyles(() =>
  StyleSheet.create({
    controls: { alignItems: "center", flexDirection: "row", justifyContent: "space-between" },
    icon: { alignItems: "center", justifyContent: "center", minHeight: 48, minWidth: 48 },
    player: {
      backgroundColor: colors.card,
      borderCurve: "continuous",
      borderRadius: 20,
      gap: 4,
      padding: 16,
    },
    side: { alignItems: "center", justifyContent: "center", minHeight: 48, minWidth: 56 },
    slider: { width: "100%" },
    speed: { color: colors.accent, fontSize: 17, fontWeight: "600" },
    time: { color: colors.secondaryText, fontSize: 13, fontVariant: ["tabular-nums"] },
    times: { flexDirection: "row", justifyContent: "space-between" },
  }),
);
