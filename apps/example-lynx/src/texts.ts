import { type Language, languageOf, textsFor } from "@plaud/example-core";

/** The language stays for the life of the page, because the host starts a new page after a change. */
export const language: Language = languageOf(lynx.__globalProps.language);

export const texts = textsFor(language);

/** Words that system controls give for free elsewhere. */
export const words = {
  en: { ok: "OK", on: "On", off: "Off", back: "Back", refresh: "Pull to refresh" },
  ko: { ok: "확인", on: "켬", off: "끔", back: "뒤로", refresh: "당겨서 새로 고침" },
}[language];
