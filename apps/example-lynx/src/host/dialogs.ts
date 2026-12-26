import { toProblem } from "@plaud/example-core";
import { texts, words } from "../texts";
import { callHost } from "./host";

export async function showMessage(title: string, message = ""): Promise<void> {
  await callHost("ask", title, message, [], words.ok);
}

export async function showProblem(error: unknown): Promise<void> {
  const problem = toProblem(error);
  if (problem.code === "unexpected") console.warn(problem.message);
  await showMessage(texts.problems[problem.code]);
}

export interface Question {
  readonly title: string;
  readonly message: string;
  readonly action: string;
  readonly isDestructive?: boolean;
}

export async function confirm({
  title,
  message,
  action,
  isDestructive = true,
}: Question): Promise<boolean> {
  const answer = await callHost<number>(
    "ask",
    title,
    message,
    [{ label: action, isDestructive }],
    texts.cancel,
  );
  return answer === 0;
}
