import type { NoteProCredentials } from "@hyperlapse122/plaud-protocol";
import type { Cloud, Environment } from "./environment";
import { Problem } from "./problem";

interface StoredAccount {
  readonly accountId: string;
  readonly accessToken: string;
  readonly apiUrl: string;
}

export interface StoredDevice {
  readonly serial: string;
  readonly signature: string;
  readonly name: string;
}

const KEYS = ["account", "publicKey", "privateKey", "device"] as const;

/**
 * The account and the device that belongs to it. After the first sign-in and the first connection, everything that the
 * device asks for is on the phone, and later connections need no server.
 */
export class Account {
  private constructor(
    private readonly environment: Environment,
    private readonly account: StoredAccount,
    private readonly publicKeyPem: string,
    readonly privateKeyPem: string,
    private stored: StoredDevice | null,
  ) {}

  static async load(environment: Environment): Promise<Account | null> {
    const [account, publicKey, privateKey, device] = await Promise.all(
      KEYS.map((key) => environment.secrets.get(key)),
    );
    if (!account || !publicKey || !privateKey) return null;
    return new Account(
      environment,
      JSON.parse(account),
      publicKey,
      privateKey,
      device ? JSON.parse(device) : null,
    );
  }

  /** Keeps the device when the same account signs in again. */
  static async signIn(environment: Environment, email: string, password: string): Promise<Account> {
    const { accountId, accessToken, apiUrl } = await environment.signIn(email, password);
    const keys = await environment.cloud(apiUrl, accessToken).getKeyPair();
    const previous = await Account.load(environment);
    if (previous && previous.account.accountId !== accountId)
      await environment.secrets.remove("device");
    // `account` comes last, because `load` ignores the rest without it.
    await environment.secrets.set("publicKey", keys.publicKeyPem);
    await environment.secrets.set("privateKey", keys.privateKeyPem);
    await environment.secrets.set(
      "account",
      JSON.stringify({ accountId, accessToken, apiUrl } satisfies StoredAccount),
    );
    const account = await Account.load(environment);
    if (!account) throw new Problem("unexpected", "the phone did not keep the account");
    return account;
  }

  async signOut(): Promise<void> {
    for (const key of KEYS) await this.environment.secrets.remove(key);
  }

  get device(): StoredDevice | null {
    return this.stored;
  }

  get cloud(): Cloud {
    return this.environment.cloud(this.account.apiUrl, this.account.accessToken);
  }

  async saveDevice(device: StoredDevice | null): Promise<void> {
    if (device) await this.environment.secrets.set("device", JSON.stringify(device));
    else await this.environment.secrets.remove("device");
    this.stored = device;
  }

  credentials(device: StoredDevice): NoteProCredentials {
    return {
      accountId: this.account.accountId,
      serialSignature: device.signature,
      publicKeyPem: this.publicKeyPem,
      privateKeyPem: this.privateKeyPem,
    };
  }
}
