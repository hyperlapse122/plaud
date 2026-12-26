import type { ReactNode } from "@lynx-js/react";
import { words } from "../texts";
import { useApp } from "./AppProvider";
import { Control } from "./Control";
import { Icon } from "./Icon";
import { Txt } from "./Txt";
import { usePhone } from "./phone";

interface HeaderAction {
  readonly label: string;
  onTap(): void;
}

interface Props {
  readonly title: string;
  readonly hasBack?: boolean;
  readonly action?: HeaderAction | null;
  /** Lists scroll by themselves. */
  readonly isList?: boolean;
  readonly children: ReactNode;
}

export function Screen({ title, hasBack = false, action, isList = false, children }: Props) {
  const { insetTop } = usePhone();
  const { goBack } = useApp();
  return (
    <view className="app" style={{ paddingTop: `${insetTop}px` }}>
      <view className="header">
        {hasBack && (
          <Control className="header-action" label={words.back} onTap={goBack}>
            <Icon color="accent" name="back" />
          </Control>
        )}
        <Txt className="header-title" isHeading maxLines={2}>
          {title}
        </Txt>
        {action && (
          <Control className="header-action" label={action.label} onTap={action.onTap}>
            <Txt className="link-label">{action.label}</Txt>
          </Control>
        )}
      </view>
      {isList ? (
        children
      ) : (
        <scroll-view className="scroll" scroll-orientation="vertical">
          <view className="content">{children}</view>
        </scroll-view>
      )}
    </view>
  );
}
