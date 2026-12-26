import { type ReactNode, createContext, useContext, useEffect } from "@lynx-js/react";

/** True inside of a control. The control has a label, so a screen reader skips the texts in it. */
export const InsideControl = createContext(false);

interface Props {
  readonly className: string;
  readonly isHeading?: boolean;
  readonly maxLines?: number;
  readonly children: ReactNode;
}

export function Txt({ className, isHeading = false, maxLines, children }: Props) {
  const isHidden = useContext(InsideControl);
  return (
    <text
      accessibility-element={!isHidden}
      accessibility-heading={isHeading}
      className={className}
      {...(isHeading && { "accessibility-traits": "header" })}
      {...(maxLines !== undefined && { "text-maxline": String(maxLines) })}
    >
      {children}
    </text>
  );
}

/** Lets a screen reader say news that the person did not ask for. */
export function useAnnouncement(text: string | null): void {
  useEffect(() => {
    if (text) lynx.accessibilityAnnounce({ content: text }, () => undefined);
  }, [text]);
}

export function ProblemText({ children }: { readonly children: string }) {
  useAnnouncement(children);
  return <Txt className="problem">{children}</Txt>;
}
