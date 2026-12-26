import {
  AccountRejectedError,
  DisconnectedError,
  RecordingActiveError,
  TransferAbortedError,
  type RadioProblem,
} from "@hyperlapse122/plaud-protocol";
import { AccountError, ResponseKeyMissingError } from "@hyperlapse122/plaud-protocol/account";
import { NoVerifiedCopyError } from "@hyperlapse122/plaud-protocol/library";

export type ProblemCode =
  | RadioProblem
  | "accountRejected"
  | "boundElsewhere"
  | "deviceNotFound"
  | "disconnected"
  | "recordingActive"
  | "transferStopped"
  | "usbDisk"
  | "storageFull"
  | "microphoneFailed"
  | "batteryEmpty"
  | "updating"
  | "settingNotApplied"
  | "nameTooLong"
  | "noCopy"
  | "notPlayable"
  | "fileFailed"
  | "wrongPassword"
  | "responseKeyMissing"
  | "signInExpired"
  | "offline"
  | "server"
  | "unexpected";

/** A failure that the app explains to the person. The message is for developers. */
export class Problem extends Error {
  constructor(
    readonly code: ProblemCode,
    message: string = code,
  ) {
    super(message);
    this.name = "Problem";
  }
}

/** The server sends this status for a device that belongs to another account. */
const BOUND_ELSEWHERE = -16010;

function codeOf(error: unknown): ProblemCode {
  if (error instanceof AccountRejectedError) return "accountRejected";
  if (error instanceof DisconnectedError) return "disconnected";
  if (error instanceof RecordingActiveError) return "recordingActive";
  if (error instanceof TransferAbortedError) return "transferStopped";
  if (error instanceof NoVerifiedCopyError) return "noCopy";
  if (error instanceof ResponseKeyMissingError) return "responseKeyMissing";
  if (error instanceof AccountError) {
    if (error.httpStatus === 401) return "signInExpired";
    return error.status === BOUND_ELSEWHERE ? "boundElsewhere" : "server";
  }
  // The engines have no common error for a request that does not reach the server.
  if (error instanceof Error && /network|fetch/i.test(error.message)) return "offline";
  return "unexpected";
}

export function toProblem(error: unknown): Problem {
  if (error instanceof Problem) return error;
  return new Problem(codeOf(error), error instanceof Error ? error.message : String(error));
}
