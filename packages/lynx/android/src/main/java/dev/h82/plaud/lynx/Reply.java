package dev.h82.plaud.lynx;

import com.lynx.react.bridge.Callback;

/** Answers one call from JavaScript. */
final class Reply {
  private final Callback callback;

  Reply(Callback callback) {
    this.callback = callback;
  }

  void succeed(Object value) {
    callback.invoke(PlaudBleModule.json("value", value).toString());
  }

  void fail(String error, Integer status) {
    callback.invoke(PlaudBleModule.json("error", error, "status", status).toString());
  }
}
