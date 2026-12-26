import { texts } from "../texts";
import { useApp } from "../ui/AppProvider";
import { Button } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { Txt } from "../ui/Txt";
import { usePhone } from "../ui/phone";
import { useAction } from "../ui/useAction";

export function WelcomeScreen() {
  const { open, setSimulated } = useApp();
  const { platform, insetTop, insetBottom } = usePhone();
  const { isBusy, run } = useAction();
  return (
    <scroll-view className="scroll" scroll-orientation="vertical">
      <view
        className="content"
        style={{ paddingTop: `${insetTop + 48}px`, paddingBottom: `${insetBottom + 24}px` }}
      >
        <Icon color="accent" name="recordings" size={56} />
        <Txt className="title" isHeading>
          {texts.welcomeTitle}
        </Txt>
        <Txt className="text">{texts.welcomeText}</Txt>
        {platform === "ios" && <Txt className="secondary">{texts.backupNote}</Txt>}
        <view className="section" style={{ marginTop: "16px" }}>
          <Button label={texts.signIn} look="filled" onTap={() => open({ screen: "signIn" })} />
          <Button
            isDisabled={isBusy}
            label={texts.trySimulator}
            onTap={() => run(() => setSimulated(true))}
          />
        </view>
      </view>
    </scroll-view>
  );
}
