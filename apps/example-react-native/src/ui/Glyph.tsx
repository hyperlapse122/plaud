import { SymbolView, type SymbolViewProps } from "expo-symbols";
import { Platform } from "react-native";

interface Props {
  readonly name: SymbolViewProps["name"];
  readonly size: number;
  readonly color: SymbolViewProps["tintColor"];
}

/** On Android a symbol is a letter, which grows with the text size of the phone. Its box must grow too. */
export function Glyph({ name, size, color }: Props) {
  return (
    <SymbolView
      name={name}
      size={size}
      style={
        Platform.OS === "android" && {
          height: "auto",
          minHeight: size,
          minWidth: size,
          width: "auto",
        }
      }
      tintColor={color}
    />
  );
}
