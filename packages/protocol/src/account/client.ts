import { base64ToBytes } from "../base64.js";
import { utf8Decode } from "../bytes.js";
import { openFernetToken } from "./responseCipher.js";

export const DEFAULT_API_URL = "https://api.plaud.ai";

export interface HttpReply {
  readonly ok: boolean;
  readonly status: number;
  text(): Promise<string>;
}

export type Fetch = (
  url: string,
  init: {
    readonly method: string;
    readonly headers: Record<string, string>;
    readonly body?: string;
  },
) => Promise<HttpReply>;

export interface AccountClientOptions {
  /** The host of the region of the account. `signIn` finds it. */
  readonly apiUrl?: string;
  readonly fetch?: Fetch;
  /** Opens the encrypted replies of `signSerial` and `getKeyPair`. Base64url, 32 bytes. This SDK does not include it. */
  readonly responseKey?: string | undefined;
}

export interface Session {
  readonly accountId: string;
  readonly accessToken: string;
  readonly apiUrl: string;
}

export interface KeyPair {
  readonly publicKeyPem: string;
  readonly privateKeyPem: string;
}

export interface DeviceRegistration {
  readonly serial: string;
  readonly name: string;
  readonly model: string;
  readonly versionCode: number;
}

export interface FirmwareVersion {
  /** For example `V67585`. */
  readonly version: string;
  readonly versionCode: number;
}

/** The server answered with an error. */
export class AccountError extends Error {
  /** `httpStatus` is 200 when only the reply itself reports the error in `status`. */
  constructor(
    message: string,
    readonly httpStatus: number,
    readonly status: number | null = null,
  ) {
    super(message);
    this.name = "AccountError";
  }
}

/** The server encrypts this reply, and the client has no `responseKey`. No request was sent. */
export class ResponseKeyMissingError extends Error {
  constructor() {
    super("this request needs a response key");
    this.name = "ResponseKeyMissingError";
  }
}

type Json = Record<string, unknown>;

const isObject = (value: unknown): value is Json =>
  typeof value === "object" && value !== null && !Array.isArray(value);
const objectOf = (value: unknown): Json => (isObject(value) ? value : {});

const HEADERS = {
  Accept: "application/json",
  "User-Agent": "plaud-sdk",
};
/** The server answers the firmware request only for a known app version. */
const APP_VERSION = { "app-versionNumber": "4.8.0" };

const REGION_REDIRECT = -302;

interface Request {
  readonly method: "GET" | "POST";
  readonly path: string;
  readonly json?: Json;
  readonly form?: Readonly<Record<string, string>>;
  readonly encryptedReply?: boolean;
  readonly headers?: Readonly<Record<string, string>>;
}

function formBody(values: Readonly<Record<string, string>>): string {
  return Object.entries(values)
    .map(([name, value]) => `${encodeURIComponent(name)}=${encodeURIComponent(value)}`)
    .join("&");
}

function parseReply(text: string, responseKey: string | undefined): Json {
  const body = text.trim();
  if (body === "") return {};
  if (body.startsWith("{")) return objectOf(JSON.parse(body));
  if (responseKey === undefined) throw new ResponseKeyMissingError();
  const token: unknown = body.startsWith('"') ? JSON.parse(body) : body;
  return objectOf(JSON.parse(openFernetToken(String(token), responseKey)));
}

/** The calls to the Plaud server that a device connection needs. */
export class AccountClient {
  readonly apiUrl: string;
  private readonly fetch: Fetch;
  private readonly responseKey: string | undefined;

  constructor(
    private readonly accessToken: string | null,
    options: AccountClientOptions = {},
  ) {
    this.apiUrl = (options.apiUrl ?? DEFAULT_API_URL).replace(/\/+$/u, "");
    this.fetch = options.fetch ?? ((url, init) => fetch(url, init));
    this.responseKey = options.responseKey;
  }

  /** Signs in with email and password. The server can name another host for the region of the account. */
  static async signIn(
    email: string,
    password: string,
    options: AccountClientOptions = {},
  ): Promise<Session> {
    const request: Request = {
      method: "POST",
      path: "/user-app/no-auth/auth/access-token",
      form: { username: email, password, client_id: "android" },
    };
    let client = new AccountClient(null, options);
    let reply = await client.send(request);
    if (reply.status === REGION_REDIRECT) {
      const { api } = objectOf(objectOf(reply.data).domains);
      if (typeof api !== "string" || api === "")
        throw new AccountError("the reply names no regional host", 200);
      client = new AccountClient(null, { ...options, apiUrl: api });
      reply = await client.send(request);
    }
    const { uid, access_token: accessToken } = checkStatus(reply);
    if (typeof uid !== "string" || typeof accessToken !== "string" || uid === "") {
      throw new AccountError("the sign-in reply has no account", 200);
    }
    return { accountId: uid, accessToken, apiUrl: client.apiUrl };
  }

  /** The signature that a device wants before it accepts a phone. It stays valid, so store it. */
  async signSerial(serial: string): Promise<string> {
    const data = await this.data({
      method: "POST",
      path: "/device-app/device/sn-sign",
      json: { sns: [serial] },
      encryptedReply: true,
    });
    const signature = objectOf(data.signature)[serial];
    if (typeof signature !== "string" || signature === "")
      throw new AccountError("the reply has no signature", 200);
    return signature;
  }

  /** The RSA key pair of the account. It opens the connection and the recordings, so store it like a password. */
  async getKeyPair(): Promise<KeyPair> {
    const data = await this.data({
      method: "POST",
      path: "/device-app/e2ee/gen_key",
      encryptedReply: true,
    });
    const pem = (name: string): string => {
      const text = data[name];
      const base64 = data[`${name}_base64`];
      if (typeof text === "string") return text;
      if (typeof base64 === "string") return utf8Decode(base64ToBytes(base64));
      throw new AccountError("the reply has no key pair", 200);
    };
    return { publicKeyPem: pem("public_key"), privateKeyPem: pem("private_key") };
  }

  async isRegistered(serial: string, model: string): Promise<boolean> {
    const data = await this.data({
      method: "POST",
      path: "/device-app/device/check-sn-info",
      json: { sn: serial, model },
    });
    return data.is_bind === true;
  }

  /** Adds a device to the account. */
  async registerDevice({ serial, name, model, versionCode }: DeviceRegistration): Promise<void> {
    await this.request({
      method: "POST",
      path: "/device-app/device/bind",
      json: { sn: serial, name, model, version_number: String(versionCode) },
    });
  }

  /** The newest firmware for a device with firmware `current`. */
  async getFirmwareVersion(model: string, current: string): Promise<FirmwareVersion> {
    const reply = await this.request({
      method: "GET",
      path: `/device-app/device/version/${encodeURIComponent(model)}?version_code=${encodeURIComponent(current)}`,
      headers: APP_VERSION,
    });
    const { version_code: version, version_number: versionCode } = objectOf(
      reply.data_version ?? reply.data,
    );
    if (typeof version !== "string")
      throw new AccountError("the reply has no firmware version", 200);
    return { version, versionCode: Number(versionCode) };
  }

  private async data(request: Request): Promise<Json> {
    return objectOf((await this.request(request)).data);
  }

  private async request(request: Request): Promise<Json> {
    return checkStatus(await this.send(request));
  }

  private async send({
    method,
    path,
    json,
    form,
    headers: extra,
    encryptedReply = false,
  }: Request): Promise<Json> {
    if (encryptedReply && this.responseKey === undefined) throw new ResponseKeyMissingError();
    const headers: Record<string, string> = { ...HEADERS, ...extra };
    if (this.accessToken !== null) headers.Authorization = `Bearer ${this.accessToken}`;
    if (encryptedReply) headers["X-Encrypt-Response"] = "1";
    if (json) headers["Content-Type"] = "application/json";
    if (form) headers["Content-Type"] = "application/x-www-form-urlencoded";
    const body = json ? JSON.stringify(json) : form && formBody(form);
    const reply = await this.fetch(`${this.apiUrl}${path}`, {
      method,
      headers,
      ...(body !== undefined && { body }),
    });
    const text = await reply.text();
    if (!reply.ok) {
      throw new AccountError(
        `the server answered ${path} with HTTP status ${reply.status}`,
        reply.status,
      );
    }
    return parseReply(text, this.responseKey);
  }
}

function checkStatus(reply: Json): Json {
  if (reply.status === 0) return reply;
  const status = typeof reply.status === "number" ? reply.status : null;
  const message = typeof reply.msg === "string" ? reply.msg : "no message";
  throw new AccountError(`the server refused the request: ${message}`, 200, status);
}
