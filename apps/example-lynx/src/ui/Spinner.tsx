import { usePhone } from "./phone";

export function Spinner() {
  return <view className={usePhone().reduceMotion ? "spinner" : "spinner spinning"} />;
}
