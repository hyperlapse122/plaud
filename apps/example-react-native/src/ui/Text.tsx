import { Text as NativeText, type TextProps } from "react-native";

/** Text that iOS breaks between Korean words, not inside them. */
export function Text(props: TextProps) {
  return <NativeText lineBreakStrategyIOS="hangul-word" {...props} />;
}
