import type { Radio } from "@hyperlapse122/plaud-protocol";
import type { AccountClient, Session } from "@hyperlapse122/plaud-protocol/account";
import type { LibraryFiles } from "@hyperlapse122/plaud-protocol/library";

/** Encrypted storage that stays on this phone. */
export interface SecretStore {
  get(key: string): Promise<string | null>;
  set(key: string, value: string): Promise<void>;
  remove(key: string): Promise<void>;
}

export type Cloud = Pick<
  AccountClient,
  "getKeyPair" | "signSerial" | "getFirmwareVersion" | "isRegistered" | "registerDevice"
>;

/** Everything that the model needs from the phone or from a simulator. */
export interface Environment {
  readonly radio: Radio;
  readonly secrets: SecretStore;
  readonly files: LibraryFiles;
  signIn(email: string, password: string): Promise<Session>;
  cloud(apiUrl: string, accessToken: string): Cloud;
}
