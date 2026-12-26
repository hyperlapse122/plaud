import {
  AccountClient,
  type AccountClientOptions,
  AccountError,
} from "@hyperlapse122/plaud-protocol/account";
import type { Environment } from "./environment";
import { Problem } from "./problem";

/** The server refuses a wrong password with a status in the reply or with an HTTP status from 400 to 499. */
function isRefusal(error: unknown): boolean {
  if (!(error instanceof AccountError)) return false;
  return error.status !== null || (error.httpStatus >= 400 && error.httpStatus < 500);
}

/** The account part of an environment that uses the Plaud server. */
export function accountServer(
  options: AccountClientOptions,
): Pick<Environment, "signIn" | "cloud"> {
  return {
    cloud: (apiUrl, accessToken) => new AccountClient(accessToken, { ...options, apiUrl }),
    async signIn(email, password) {
      if (options.responseKey === undefined) throw new Problem("responseKeyMissing");
      return AccountClient.signIn(email, password, options).catch((error: unknown) => {
        throw isRefusal(error) ? new Problem("wrongPassword", (error as Error).message) : error;
      });
    },
  };
}
