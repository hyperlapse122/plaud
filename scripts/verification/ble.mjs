#!/usr/bin/env node
import { readFileSync, writeFileSync, mkdirSync, rmdirSync, existsSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import {
  NoteProSession,
  readNoteProAdvertisement,
  PROTOCOL_VERSION,
} from "../../packages/protocol/dist/index.js";
import { AccountClient } from "../../packages/protocol/dist/account/index.js";
import { central, TransportError } from "./transport.mjs";
import { Blocked, Difference, journey } from "./journey.mjs";

const action = process.argv[2] ?? "doctor";
if (
  ![
    "doctor",
    "scan",
    "connect",
    "device-info",
    "recording",
    "recordings",
    "download",
    "reconnect",
    "smoke",
    "full",
    "button",
  ].includes(action)
)
  throw new Error("Unknown BLE action");
process.umask(0o077);
mkdirSync(".verification", { recursive: true });
if (existsSync(".env.local")) process.loadEnvFile(".env.local");
const dir = process.env.PLAUD_CONFIG_DIR;
function local(name) {
  if (!dir) throw new Blocked("Set PLAUD_CONFIG_DIR for authenticated commands");
  try {
    return JSON.parse(readFileSync(join(dir, name + ".json"), "utf8"));
  } catch {
    throw new Blocked("missing or invalid " + name + ".json");
  }
}
async function credentials(serial) {
  const { session, base_url: apiUrl } = local("session");
  const keys = local("e2ee-keys");
  const responseKey = process.env.PLAUD_RESPONSE_KEY;
  if (
    !responseKey ||
    !session?.access_token ||
    !session.uid ||
    String(session.uid) !== String(local("device-ids").uid) ||
    !keys.publicKeyPem ||
    !keys.privateKeyPem ||
    !/^https:\/\/([a-z0-9-]+\.)*plaud\.ai\/?$/.test(apiUrl)
  )
    throw new Blocked("account configuration");
  const cloud = new AccountClient(session.access_token, {
    responseKey,
    apiUrl,
    fetch: (url, options) => fetch(url, { ...options, signal: AbortSignal.timeout(15000) }),
  });
  const serialSignature = await cloud.signSerial(serial);
  return { ...keys, accountId: String(session.uid), serialSignature };
}
const report = { action, time: new Date().toISOString(), checks: [], status: "NOT TESTED" };
function proof(feature, status = "PASS") {
  report.checks.push({ feature, status });
  console.log(status, feature);
}
async function run(c) {
  await c.request("doctor");
  proof("doctor");
  if (action === "doctor") return;
  const { devices } = await c.request("scan");
  proof("scan");
  const matches = devices
    .map(({ id, manufacturer }) => ({
      id,
      ad: readNoteProAdvertisement(Buffer.from(manufacturer, "base64")),
    }))
    .filter((d) => d.ad?.protocolVersion === PROTOCOL_VERSION);
  if (!matches.length) throw new Blocked("no Note Pro v20 advertisement");
  proof("advertisement");
  if (action === "scan") return;
  const targets = matches.filter(
    (d) => d.ad.serial === local("device-ids").sn && d.ad.bound === true,
  );
  if (targets.length !== 1) throw new Blocked("expected one known bound device");
  proof("target");
  const { id, ad } = targets[0];
  const auth = await credentials(ad.serial);
  proof("signature");
  const cycles = ["full", "reconnect"].includes(action) ? 3 : 1;
  for (let i = 0; i < cycles; i++) {
    const first = report.checks.length;
    const link = await c.connect(id);
    let session;
    try {
      session = await NoteProSession.open(link, auth);
      if (
        session.handshake.protocolVersion !== PROTOCOL_VERSION ||
        session.handshake.versionCode !== ad.versionCode
      )
        throw new Difference("handshake differs from advertisement");
      report.firmware = session.handshake.versionCode;
      proof("authenticate");
      await journey(session, i ? "reconnect" : action, auth.privateKeyPem, proof);
    } finally {
      if (session) await session.close();
      else await link.disconnect();
    }
    const checks = report.checks.slice(first);
    if (!["disconnect", "unsubscribe"].every((k) => checks.some((r) => r.feature === k)))
      throw new TransportError("cleanup unconfirmed");
  }
  if (cycles > 1) proof("reconnect");
}
let locked = false;
const lock = join(homedir(), ".plaud-verification-lock");
try {
  try {
    mkdirSync(lock);
    locked = true;
  } catch {
    throw new Blocked("recorder lock unavailable");
  }
  const c = central(proof);
  try {
    await run(c);
  } finally {
    await c.stop();
  }
  report.status = "PASS";
} catch (e) {
  report.status = e instanceof Blocked || e.name === "AccountError" ? "BLOCKED" : "FAIL";
  report.layer =
    e instanceof TransportError
      ? "transport"
      : e instanceof Difference
        ? "device or protocol"
        : e instanceof Blocked
          ? "prerequisite"
          : e.name === "AccountError"
            ? "account"
            : "session";
  report.reason =
    e instanceof TransportError || e instanceof Difference || e instanceof Blocked
      ? e.message
      : e.constructor.name;
  process.exitCode = report.status === "BLOCKED" ? 2 : 1;
} finally {
  if (locked) rmdirSync(lock);
  const file = ".verification/ble-" + Date.now() + ".json";
  writeFileSync(file, JSON.stringify(report, null, 2));
  console.log(report.status, action, report.layer ?? "", report.reason ?? "", file);
}
