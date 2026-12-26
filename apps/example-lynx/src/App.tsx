import { useGlobalProps } from "@lynx-js/react";
import { ChooseDeviceScreen } from "./screens/ChooseDevice";
import { DeviceScreen } from "./screens/Device";
import { RecordingScreen } from "./screens/Recording";
import { RecordingsScreen } from "./screens/Recordings";
import { RenameScreen } from "./screens/Rename";
import { SettingsScreen } from "./screens/Settings";
import { SignInScreen } from "./screens/SignIn";
import { TrashScreen } from "./screens/Trash";
import { WelcomeScreen } from "./screens/Welcome";
import { texts } from "./texts";
import { AppProvider, type Route, type Tab, useApp, useAppState } from "./ui/AppProvider";
import { Button } from "./ui/Button";
import { Control } from "./ui/Control";
import { Icon, type IconName } from "./ui/Icon";
import { ProblemText, Txt } from "./ui/Txt";
import { PhoneContext, usePhone } from "./ui/phone";

export function App() {
  const phone = useGlobalProps();
  return (
    <PhoneContext.Provider value={phone}>
      <view className={phone.isDark ? "app dark" : "app light"}>
        <AppProvider failure={(retry) => <StartFailure onRetry={retry} />}>
          <Screens />
        </AppProvider>
      </view>
    </PhoneContext.Provider>
  );
}

function StartFailure({ onRetry }: { onRetry(): void }) {
  return (
    <view className="middle">
      <ProblemText>{texts.startFailed}</ProblemText>
      <view className="buttons">
        <Button label={texts.tryAgain} look="filled" onTap={onRetry} />
      </view>
    </view>
  );
}

function Screens() {
  const { model, routes } = useApp();
  const { stage } = useAppState();
  const route = routes[routes.length - 1];
  switch (stage) {
    case "loading":
      return null;
    case "failed":
      return <StartFailure onRetry={() => void model.start()} />;
    case "signedOut":
      return route?.screen === "signIn" ? <SignInScreen /> : <WelcomeScreen />;
    case "noDevice":
      return <ChooseDeviceScreen />;
    case "ready":
      return route ? <Above route={route} /> : <Tabs />;
  }
}

function Above({ route }: { readonly route: Route }) {
  switch (route.screen) {
    case "recording":
      return <RecordingScreen sessionId={route.sessionId} />;
    case "rename":
      return <RenameScreen sessionId={route.sessionId} />;
    case "trash":
      return <TrashScreen />;
    case "signIn":
      return <Tabs />;
  }
}

const TABS: Record<Tab, IconName> = {
  recordings: "recordings",
  device: "device",
  settings: "settings",
};

function Tabs() {
  const { tab, setTab } = useApp();
  const { insetBottom } = usePhone();
  return (
    <view className="app">
      {tab === "recordings" && <RecordingsScreen />}
      {tab === "device" && <DeviceScreen />}
      {tab === "settings" && <SettingsScreen />}
      <view className="tabs" style={{ paddingBottom: `${insetBottom}px` }}>
        {(Object.keys(TABS) as Tab[]).map((name) => {
          const isSelected = name === tab;
          return (
            <Control
              className="tab"
              isSelected={isSelected}
              key={name}
              label={texts[name]}
              onTap={() => setTab(name)}
            >
              <view className={isSelected ? "tab-icon tab-icon-selected" : "tab-icon"}>
                <Icon color={isSelected ? "on-accent" : "secondary"} name={TABS[name]} />
              </view>
              <Txt
                className={isSelected ? "tab-label tab-label-selected" : "tab-label"}
                maxLines={1}
              >
                {texts[name]}
              </Txt>
            </Control>
          );
        })}
      </view>
    </view>
  );
}
