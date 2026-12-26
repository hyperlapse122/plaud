import { createContext, useContext } from "@lynx-js/react";
import type { PhoneSettings } from "../host/host";

export const PhoneContext = createContext<PhoneSettings>(lynx.__globalProps);

export const usePhone = (): PhoneSettings => useContext(PhoneContext);
