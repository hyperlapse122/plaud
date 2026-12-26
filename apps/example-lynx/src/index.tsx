import { root, useEffect, useState } from "@lynx-js/react";
import type * as AppFile from "./App";
import "./App.css";

declare function require(path: "./App"): typeof AppFile;

/** The first render also runs on the main thread, which has no native modules. */
function Start() {
  const [isReady, setReady] = useState(false);
  useEffect(() => setReady(true), []);
  if (!__BACKGROUND__ || !isReady) return <view />;
  const { App } = require("./App");
  return <App />;
}

root.render(<Start />);
