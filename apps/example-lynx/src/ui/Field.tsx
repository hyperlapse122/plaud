import { Txt } from "./Txt";

interface Props {
  readonly id: string;
  readonly label: string;
  readonly type?: "text" | "email" | "password";
  readonly initialValue?: string;
  readonly confirm: "next" | "done" | "go";
  onChange(value: string): void;
  onConfirm(): void;
}

export function Field({
  id,
  label,
  type = "text",
  initialValue = "",
  confirm,
  onChange,
  onConfirm,
}: Props) {
  return (
    <view className="field">
      <Txt className="field-label">{label}</Txt>
      <input
        accessibility-element={true}
        accessibility-label={label}
        bindconfirm={onConfirm}
        bindinput={(event) => onChange(event.detail.value)}
        className="input"
        confirm-type={confirm}
        default-value={initialValue}
        id={id}
        ios-auto-correct={type === "text"}
        ios-spell-check={type === "text"}
        type={type}
      />
    </view>
  );
}

export function focusField(id: string): void {
  lynx.createSelectorQuery().select(`#${id}`).invoke({ method: "focus" }).exec();
}
