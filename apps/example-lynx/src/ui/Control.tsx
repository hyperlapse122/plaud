import type { ReactNode } from "@lynx-js/react";
import { InsideControl } from "./Txt";

interface Props {
  readonly label: string;
  readonly className?: string;
  readonly role?: "button" | "switch" | "tab";
  readonly value?: string;
  readonly isSelected?: boolean;
  readonly isDisabled?: boolean;
  onTap(): void;
  readonly children: ReactNode;
}

/** Anything that reacts to a tap, as one element for a screen reader. */
export function Control({
  label,
  className = "",
  role = "button",
  value,
  isSelected = false,
  isDisabled = false,
  onTap,
  children,
}: Props) {
  const traits = ["button", isSelected && "selected", isDisabled && "disabled"].filter(Boolean);
  return (
    <view
      accessibility-element={true}
      accessibility-label={label}
      // The types allow one value, and the platforms read a list.
      accessibility-traits={traits.join(",") as "button"}
      bindtap={() => {
        if (!isDisabled) onTap();
      }}
      className={`${className} ${isDisabled ? "inactive" : "pressable"}`}
      {...(role === "switch" && { "accessibility-role-description": "switch" })}
      {...(value !== undefined && { "accessibility-value": value })}
    >
      <InsideControl.Provider value={true}>{children}</InsideControl.Provider>
    </view>
  );
}
