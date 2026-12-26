#!/usr/bin/env node
import { execFileSync } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import { setTimeout as delay } from "node:timers/promises";
const [platform, feature] = process.argv.slice(2);
const driver = process.env.PLAUD_DRIVER;
if (
  !driver ||
  !/^(react-native|lynx)-(android|ios)$/.test(platform) ||
  !["welcome", "connection", "device", "recording", "disconnect", "reconnect", "playback"].includes(
    feature,
  )
)
  throw new Error(
    "Set PLAUD_DRIVER to the bound executable and choose a physical target and journey.",
  );
const observations = [];
function execute(...args) {
  return execFileSync(driver, args, {
    encoding: "utf8",
    timeout: 30000,
    stdio: ["ignore", "pipe", "pipe"],
  });
}
function observe(snapshot, label) {
  const escaped = label.split("|").map((x) => '"' + x + '"');
  return snapshot
    .split("\n")
    .find((line) => escaped.some((value) => line.includes(value)) && !line.includes("[disabled]"))
    ?.match(/@e\d+/)?.[0];
}
async function wait(test, label, interactive = false) {
  const end = Date.now() + 20000;
  do {
    const snapshot =
      platform.endsWith("ios") || interactive ? execute("snapshot", "-i") : execute("snapshot");
    if (
      !snapshot
        .split("\n")
        .includes("App: dev.h82.plaud.example" + (platform.startsWith("lynx") ? ".lynx" : ""))
    )
      throw new Error("target");
    const found = test(snapshot);
    if (found) {
      observations.push(label);
      return found;
    }
    await delay(300);
  } while (Date.now() < end);
  throw new Error("timeout");
}
async function tap(label) {
  const ref = await wait((s) => observe(s, label), "found " + label, true);
  execute("click", ref);
  observations.push("tapped " + label);
}
const connected = () => wait((s) => /연결됨|\bConnected\b/.test(s), "connected");
const idle = () => wait((s) => observe(s, "녹음 시작|Record"), "record available");
const result = { environment: platform, feature, status: "NOT TESTED", observations };
try {
  if (feature === "welcome")
    await wait(
      (s) => observe(s, "로그인|Sign in") && /가상 기기|simulated device/i.test(s),
      "real and simulated choices",
    );
  if (feature === "connection") await connected();
  if (feature === "device") {
    await connected();
    await wait(
      (s) => /V\d{5,}/.test(s) && /GB|MB/.test(s) && /배터리|Battery/.test(s) && /\d+%/.test(s),
      "firmware, capacity and battery",
    );
  }
  if (feature === "recording") {
    await connected();
    await idle();
    await tap("녹음 시작|Record");
    await wait(
      (s) => /녹음 중|\bRecording\b/.test(s) && observe(s, "일시 정지|Pause"),
      "recording",
    );
    await tap("일시 정지|Pause");
    await wait((s) => /일시 정지됨|Paused/.test(s) && observe(s, "계속|Resume"), "paused");
    await tap("계속|Resume");
    await wait((s) => observe(s, "일시 정지|Pause") && observe(s, "종료|Stop"), "resumed");
    await tap("종료|Stop");
    await idle();
  }
  if (["disconnect", "reconnect"].includes(feature)) {
    await connected();
    await tap("연결 해제|Disconnect");
    await wait((s) => observe(s, "연결|Connect"), "connect available", true);
    if (feature === "reconnect") {
      await tap("연결|Connect");
      await connected();
    }
  }
  if (feature === "playback") {
    await wait((s) => /휴대폰과 기기|Phone and device/i.test(s), "local copy");
    await tap("재생|Play");
    await wait((s) => /일시 정지|Pause/.test(s) && /00:0[1-9], 00:/.test(s), "playhead advanced");
  }
  result.status = "PASS";
} catch (e) {
  result.status = e.message === "timeout" ? "FAIL" : "BLOCKED";
  result.reason =
    e.message === "timeout"
      ? "Expected screen did not appear"
      : "Check the bound driver and active application";
  process.exitCode = 1;
} finally {
  mkdirSync(".verification/mobile", { recursive: true });
  const file = ".verification/mobile/" + platform + "-" + Date.now() + ".json";
  writeFileSync(file, JSON.stringify(result, null, 2));
  console.log(result.status, feature, observations, file);
}
