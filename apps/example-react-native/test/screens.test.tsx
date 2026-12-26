import { SimulatedNotePro, memoryFiles } from "@hyperlapse122/plaud-protocol/simulator";
import {
  Problem,
  SIMULATED_SECRETS,
  memorySecrets,
  simulatorEnvironment,
} from "@plaud/example-core";
import { act, configure, fireEvent, screen, waitFor } from "@testing-library/react-native";
import { router } from "expo-router";
import { renderRouter } from "expo-router/testing-library";
import { Alert } from "react-native";
import { phoneEnvironment } from "@/phoneEnvironment";

jest.mock("@/phoneEnvironment", () => ({
  libraryFiles: () => ({ uri: (path: string) => `file:///${path}` }),
  phoneEnvironment: jest.fn(),
}));

// The first connection searches and exchanges keys.
configure({ asyncUtilTimeout: 5000 });
jest.setTimeout(20000);

jest.mock("expo-audio", () => {
  const player = {
    play: jest.fn(),
    pause: jest.fn(),
    seekTo: jest.fn(async () => undefined),
    setActiveForLockScreen: jest.fn(),
  };
  return {
    setAudioModeAsync: jest.fn(async () => undefined),
    useAudioPlayer: () => player,
    useAudioPlayerStatus: () => ({ currentTime: 0, playing: false, didJustFinish: false }),
  };
});

async function open(options: { signedIn: boolean; signIn?: () => Promise<never> }) {
  const device = new SimulatedNotePro({ recordingSeconds: [2] });
  const secrets = memorySecrets(options.signedIn ? SIMULATED_SECRETS : {});
  const environment = simulatorEnvironment(device, memoryFiles(), secrets);
  jest
    .mocked(phoneEnvironment)
    .mockReturnValue({ ...environment, ...(options.signIn && { signIn: options.signIn }) });
  // `renderRouter` installs fake timers, but the simulated device needs time to pass.
  jest.spyOn(jest, "useFakeTimers").mockReturnValue(jest);
  await renderRouter("./src/app");
  return device;
}

test("a person signs in, chooses the device and sees the recording", async () => {
  await open({ signedIn: false });
  await screen.findByText("Try with a simulated device");
  await fireEvent.press(await screen.findByRole("button", { name: "Sign in" }));
  await fireEvent.changeText(await screen.findByLabelText("Email"), "person@example.com");
  await fireEvent.changeText(screen.getByLabelText("Password"), "secret");
  await fireEvent.press(screen.getByRole("button", { name: "Sign in" }));
  await fireEvent.press(await screen.findByRole("button", { name: /Plaud Note Pro ·· 0001/ }));
  expect(await screen.findByText(/Connected · 82%/)).toBeOnTheScreen();
});

test("a wrong password is explained next to the form", async () => {
  await open({ signedIn: false, signIn: () => Promise.reject(new Problem("wrongPassword")) });
  await fireEvent.press(await screen.findByRole("button", { name: "Sign in" }));
  await fireEvent.changeText(await screen.findByLabelText("Email"), "person@example.com");
  await fireEvent.changeText(screen.getByLabelText("Password"), "wrong");
  await fireEvent.press(screen.getByRole("button", { name: "Sign in" }));
  expect(await screen.findByText("The email or the password is wrong.")).toBeOnTheScreen();
});

test("the buttons record on the device and stop again", async () => {
  const device = await open({ signedIn: true });
  await fireEvent.press(await screen.findByRole("button", { name: "Record" }));
  await fireEvent.press(await screen.findByRole("button", { name: "Pause" }));
  await fireEvent.press(await screen.findByRole("button", { name: "Resume" }));
  await screen.findByRole("button", { name: "Pause" });
  await fireEvent.press(screen.getByRole("button", { name: "Stop" }));
  await screen.findByRole("button", { name: "Record" });
  expect(device.sessionIds).toHaveLength(2);
});

test("deleting from the device asks first", async () => {
  const device = await open({ signedIn: true });
  const alert = jest.spyOn(Alert, "alert").mockImplementation(() => undefined);
  await screen.findByText(/Connected/);
  await waitFor(() => expect(screen.queryByText("On the device only")).toBeNull(), {
    timeout: 4000,
  });
  await fireEvent.press(await screen.findByText(/00:0[12]/));
  await fireEvent.press(await screen.findByRole("button", { name: "Delete from device" }));
  expect(device.sessionIds).toHaveLength(1);
  const buttons = alert.mock.calls[0]?.[2];
  await act(async () => buttons?.find((button) => button.style === "destructive")?.onPress?.());
  await waitFor(() => expect(device.sessionIds).toHaveLength(0));
});

test("each tab opens its own first screen", async () => {
  await open({ signedIn: true });
  expect(await screen.findByRole("button", { name: "Record" })).toBeOnTheScreen();
  expect(screen).toHavePathname("/");
  await act(() => router.navigate("/settings"));
  expect(screen).toHavePathname("/settings");
  expect(screen.queryByText("The trash is empty")).toBeNull();
});
