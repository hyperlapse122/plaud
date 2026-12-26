import { Children, type ReactNode } from "@lynx-js/react";
import { words } from "../texts";
import { Control } from "./Control";
import { Icon } from "./Icon";
import { InsideControl, Txt } from "./Txt";

interface SectionProps {
  readonly title?: string;
  readonly note?: string | null;
  readonly children: ReactNode;
}

/** A group of rows. */
export function Section({ title, note, children }: SectionProps) {
  return (
    <view className="section">
      {title !== undefined && (
        <Txt className="section-title" isHeading>
          {title}
        </Txt>
      )}
      <view className="section-rows">
        {(Children.toArray(children) as ReactNode[]).map((row, index) => (
          <view className={index === 0 ? "" : "row-divided"} key={index}>
            {row}
          </view>
        ))}
      </view>
      {note && (
        <view className="section-note">
          <Txt className="secondary">{note}</Txt>
        </view>
      )}
    </view>
  );
}

export function ValueRow({ name, value }: { readonly name: string; readonly value: string }) {
  return (
    <view accessibility-element={true} accessibility-label={`${name}, ${value}`} className="row">
      <InsideControl.Provider value={true}>
        <Txt className="text row-name">{name}</Txt>
        <Txt className="text secondary row-value">{value}</Txt>
      </InsideControl.Provider>
    </view>
  );
}

interface ActionRowProps {
  readonly label: string;
  readonly isDestructive?: boolean;
  readonly isDisabled?: boolean;
  onTap(): void;
}

export function ActionRow({ label, isDestructive = false, ...control }: ActionRowProps) {
  return (
    <Control className="row" label={label} {...control}>
      <Txt className={isDestructive ? "link-label destructive" : "link-label"}>{label}</Txt>
    </Control>
  );
}

interface LinkRowProps {
  readonly name: string;
  readonly value: string;
  onTap(): void;
}

export function LinkRow({ name, value, onTap }: LinkRowProps) {
  return (
    <Control className="row" label={`${name}, ${value}`} onTap={onTap}>
      <Txt className="text row-name">{name}</Txt>
      <Txt className="text secondary row-value">{value}</Txt>
      <Icon color="secondary" name="forward" size={18} />
    </Control>
  );
}

interface ChoiceRowProps {
  readonly label: string;
  readonly isSelected: boolean;
  readonly isDisabled: boolean;
  onTap(): void;
}

export function ChoiceRow({ label, ...control }: ChoiceRowProps) {
  return (
    <Control className="row" label={label} {...control}>
      <Txt className="text row-main">{label}</Txt>
      {control.isSelected && <Icon color="accent" name="check" />}
    </Control>
  );
}

interface SwitchRowProps {
  readonly label: string;
  readonly isOn: boolean;
  readonly isDisabled?: boolean;
  onChange(isOn: boolean): void;
}

export function SwitchRow({ label, isOn, isDisabled = false, onChange }: SwitchRowProps) {
  return (
    <Control
      className="row"
      isDisabled={isDisabled}
      label={label}
      onTap={() => onChange(!isOn)}
      role="switch"
      value={isOn ? words.on : words.off}
    >
      <Txt className="text row-main">{label}</Txt>
      <view className={isOn ? "switch switch-on" : "switch"}>
        <view className="switch-thumb">
          {isOn && <Icon color="accent" name="check" size={18} />}
        </view>
      </view>
    </Control>
  );
}
