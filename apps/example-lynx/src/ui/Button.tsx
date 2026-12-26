import { Control } from "./Control";
import { Icon, type IconName } from "./Icon";
import { Spinner } from "./Spinner";
import { Txt } from "./Txt";
import type { Color } from "./colors";

/** `filled` is for the main action of a screen. */
type Look = "filled" | "plain" | "danger";

const ICON_COLORS: Record<Look, Color> = {
  filled: "on-accent",
  plain: "accent",
  danger: "on-danger",
};

interface Props {
  readonly label: string;
  readonly icon?: IconName;
  readonly look?: Look;
  readonly isDisabled?: boolean;
  readonly isBusy?: boolean;
  onTap(): void;
}

export function Button({
  label,
  icon,
  look = "plain",
  isDisabled = false,
  isBusy = false,
  onTap,
}: Props) {
  return (
    <Control
      className={`button button-${look}`}
      isDisabled={isDisabled || isBusy}
      label={label}
      onTap={onTap}
    >
      {isBusy ? <Spinner /> : icon && <Icon color={ICON_COLORS[look]} name={icon} size={22} />}
      <Txt className={`button-label button-label-${look}`}>{label}</Txt>
    </Control>
  );
}
