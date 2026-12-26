import type { LinkState } from "./deviceLink";
import type { Texts } from "./texts";

const PHASES = {
  off: "linkOff",
  searching: "linkSearching",
  connecting: "linkConnecting",
  connected: "linkConnected",
  waiting: "linkWaiting",
} as const satisfies Record<LinkState["phase"], keyof Texts>;

export const linkText = (link: LinkState, texts: Texts): string => texts[PHASES[link.phase]];

/** Why there is no connection, or null. */
export function linkProblem(link: LinkState, texts: Texts): string | null {
  return "problem" in link && link.problem ? texts.problems[link.problem.code] : null;
}
