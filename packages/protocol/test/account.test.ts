import { createCipheriv, createHmac, randomBytes } from "node:crypto";
import { describe, expect, it } from "vite-plus/test";
import {
  AccountClient,
  AccountError,
  type Fetch,
  ResponseKeyMissingError,
} from "../src/account/index.js";

const KEY = randomBytes(32);
const responseKey = KEY.toString("base64url");

function fernet(reply: unknown): string {
  const iv = randomBytes(16);
  const cipher = createCipheriv("aes-128-cbc", KEY.subarray(16), iv);
  const signed = Buffer.concat([
    Buffer.of(0x80),
    Buffer.alloc(8),
    iv,
    cipher.update(JSON.stringify(reply)),
    cipher.final(),
  ]);
  return Buffer.concat([
    signed,
    createHmac("sha256", KEY.subarray(0, 16)).update(signed).digest(),
  ]).toString("base64url");
}

type Call = { readonly url: string } & Parameters<Fetch>[1];

function server(...replies: readonly unknown[]): {
  readonly fetch: Fetch;
  readonly calls: Call[];
} {
  const calls: Call[] = [];
  const queue = [...replies];
  return {
    calls,
    fetch: async (url, init) => {
      calls.push({ url, ...init });
      const reply = queue.shift();
      const http = (reply as { http?: number }).http ?? 200;
      return {
        ok: http === 200,
        status: http,
        text: async () => (typeof reply === "string" ? reply : JSON.stringify(reply)),
      };
    },
  };
}

describe("sign-in", () => {
  it("follows the region of the account", async () => {
    const { fetch, calls } = server(
      { status: -302, data: { domains: { api: "https://region.invalid/" } } },
      { status: 0, uid: "user", access_token: "token" },
    );
    const session = await AccountClient.signIn("a+b@example.com", "p&ss wörd", { fetch });
    expect(session).toEqual({
      accountId: "user",
      accessToken: "token",
      apiUrl: "https://region.invalid",
    });
    expect(calls.map((call) => new URL(call.url).host)).toEqual(["api.plaud.ai", "region.invalid"]);
    expect(Object.fromEntries(new URLSearchParams(calls[1]?.body))).toMatchObject({
      username: "a+b@example.com",
      password: "p&ss wörd",
    });
  });

  it("reports a refusal with its status", async () => {
    await expect(
      AccountClient.signIn("a", "b", { fetch: server({ status: -1, msg: "no" }).fetch }),
    ).rejects.toMatchObject({
      name: "AccountError",
      status: -1,
    });
    await expect(
      AccountClient.signIn("a", "b", { fetch: server({ http: 401 }).fetch }),
    ).rejects.toMatchObject({ httpStatus: 401 });
  });
});

describe("encrypted replies", () => {
  it("opens the signature and the key pair", async () => {
    const { fetch, calls } = server(
      fernet({ status: 0, data: { signature: { serial: "c2ln" } } }),
      JSON.stringify(
        fernet({ status: 0, data: { public_key_base64: "UFVC", private_key: "PRIV" } }),
      ),
    );
    const client = new AccountClient("token", { fetch, responseKey });
    expect(await client.signSerial("serial")).toBe("c2ln");
    expect(await client.getKeyPair()).toEqual({ publicKeyPem: "PUB", privateKeyPem: "PRIV" });
    expect(calls[0]?.headers).toMatchObject({
      Authorization: "Bearer token",
      "X-Encrypt-Response": "1",
    });
  });

  it("sends nothing without a response key", async () => {
    const { fetch, calls } = server();
    await expect(new AccountClient("token", { fetch }).signSerial("serial")).rejects.toBeInstanceOf(
      ResponseKeyMissingError,
    );
    expect(calls).toEqual([]);
  });

  it("rejects a reply that another key encrypted", async () => {
    const other = randomBytes(32).toString("base64url");
    const { fetch } = server(fernet({ status: 0 }));
    await expect(
      new AccountClient("token", { fetch, responseKey: other }).getKeyPair(),
    ).rejects.toThrow(/does not open/);
  });
});

it("reads the newest firmware version", async () => {
  const { fetch, calls } = server({
    status: 0,
    data_version: { version_code: "V67585", version_number: 67585 },
  });
  const version = await new AccountClient("token", { fetch }).getFirmwareVersion("881", "V67328");
  expect(version).toEqual({ version: "V67585", versionCode: 67585 });
  expect(calls[0]?.url).toContain("/version/881?version_code=V67328");
});

it("reports a refused request", async () => {
  const { fetch } = server({ status: 1, msg: "refused" });
  await expect(
    new AccountClient("token", { fetch }).isRegistered("serial", "881"),
  ).rejects.toBeInstanceOf(AccountError);
});
