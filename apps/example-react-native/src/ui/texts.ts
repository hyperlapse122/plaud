import { languageOf, textsFor } from "@plaud/example-core";
import { getLocales } from "expo-localization";

export const language = languageOf(getLocales()[0]?.languageCode);
export const texts = textsFor(language);
