import { Column, FieldGroup, ListItem, Row, Spacer, Text } from "@expo/ui";
import type { ReactNode } from "react";
import { useWindowDimensions } from "react-native";
import { colors, themedStyles } from "./colors";

const styles = themedStyles(() => ({
  primary: { color: colors.text },
  secondary: { color: colors.secondaryText },
}));

/** A function, because `FieldGroup.Section` finds its footer by type among its children. */
export function footer(text: string | null): ReactNode {
  return (
    text !== null && (
      <FieldGroup.SectionFooter>
        <Text textStyle={{ ...styles.secondary, fontSize: 13 }}>{text}</Text>
      </FieldGroup.SectionFooter>
    )
  );
}

const STACK_FROM_FONT_SCALE = 1.5;

export function ValueRow({ name, value }: { name: string; value: string }) {
  const { fontScale } = useWindowDimensions();
  if (fontScale >= STACK_FROM_FONT_SCALE) {
    return (
      <Column>
        <Text textStyle={styles.primary}>{name}</Text>
        <Text textStyle={styles.secondary}>{value}</Text>
      </Column>
    );
  }
  return (
    <Row alignment="center">
      <Text textStyle={styles.primary}>{name}</Text>
      <Spacer flexible />
      <Text textStyle={styles.secondary}>{value}</Text>
    </Row>
  );
}

/** Opens a screen that belongs to the value. A function for the same reason as `footer`: Android looks for `ListItem`. */
export function linkRow(name: string, value: string, onPress: () => void): ReactNode {
  return (
    <ListItem
      onPress={onPress}
      trailing={<Text textStyle={{ color: colors.accent }}>{value}</Text>}
    >
      <Text textStyle={styles.primary}>{name}</Text>
    </ListItem>
  );
}

export function actionRow(
  name: string,
  onPress: () => void,
  { isDestructive = false } = {},
): ReactNode {
  return (
    <ListItem onPress={onPress}>
      <Text textStyle={{ color: isDestructive ? colors.danger : colors.accent }}>{name}</Text>
    </ListItem>
  );
}
