package dev.h82.plaud.example.lynx;

import android.app.Activity;
import android.content.Context;
import android.content.ContextWrapper;
import android.os.Handler;
import android.os.Looper;
import com.lynx.jsbridge.LynxMethod;
import com.lynx.jsbridge.LynxModule;
import com.lynx.react.bridge.Callback;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

public final class HostModule extends LynxModule {
  static final String NAME = "PlaudExample";

  interface Work<Value> {
    Value run() throws Exception;
  }

  private final Handler main = new Handler(Looper.getMainLooper());
  private final ExecutorService disk = Executors.newSingleThreadExecutor();
  private final HostFiles files;
  private final HostSecrets secrets;
  private final HostPlayer player;
  private final HostScreen screen;

  public HostModule(Context context) {
    super(context);
    Activity activity = activityOf(context);
    files = new HostFiles(activity.getFilesDir());
    secrets = new HostSecrets(activity);
    player = new HostPlayer(activity);
    screen = new HostScreen(activity);
  }

  @LynxMethod
  public void call(String method, String json, Callback callback) {
    JSONArray args;
    try {
      args = new JSONArray(json);
    } catch (JSONException error) {
      callback.invoke(failure(error));
      return;
    }
    switch (method) {
      case "size":
        reply(callback, () -> files.size(args.getString(0)));
        return;
      case "sync":
        reply(callback, () -> files.sync(args.getString(0)));
        return;
      case "move":
        reply(callback, () -> files.move(args.getString(0), args.getString(1)));
        return;
      case "remove":
        reply(callback, () -> files.remove(args.getString(0)));
        return;
      case "list":
        reply(callback, () -> files.list(args.getString(0)));
        return;
      case "removeEmptyFolder":
        reply(callback, () -> files.removeEmptyFolder(args.getString(0)));
        return;
      case "removeFolder":
        reply(callback, () -> files.removeFolder(args.getString(0)));
        return;
      case "isSameFile":
        reply(callback, () -> files.isSameFile(args.getString(0), args.getString(1)));
        return;
      case "getSecret":
        reply(callback, () -> secrets.get(args.getString(0)));
        return;
      case "setSecret":
        reply(callback, () -> secrets.set(args.getString(0), args.getString(1)));
        return;
      case "removeSecret":
        reply(callback, () -> secrets.remove(args.getString(0)));
        return;
      default:
        main.post(() -> callOnMain(method, args, callback));
    }
  }

  @LynxMethod
  public void read(String path, Callback callback) {
    disk.execute(() -> {
      try {
        callback.invoke((Object) files.read(path));
      } catch (Exception error) {
        callback.invoke(messageOf(error));
      }
    });
  }

  @LynxMethod
  public void write(String path, byte[] data, Callback callback) {
    finish(callback, () -> files.write(path, bytes(data)));
  }

  @LynxMethod
  public void append(String path, byte[] data, Callback callback) {
    finish(callback, () -> files.append(path, bytes(data)));
  }

  /** Lynx passes an empty ArrayBuffer as null. */
  private static byte[] bytes(byte[] data) {
    return data == null ? new byte[0] : data;
  }

  @Override
  public void destroy() {
    super.destroy();
    disk.shutdown();
    main.post(() -> {
      player.close();
      screen.close();
    });
  }

  private void callOnMain(String method, JSONArray args, Callback callback) {
    try {
      switch (method) {
        case "ask":
          screen.ask(args.getString(0), args.getString(1), args.getJSONArray(2), args.getString(3),
              answer -> callback.invoke(success(answer)));
          return;
        case "share":
          screen.share(files.file(args.getString(0)));
          break;
        case "tick":
          screen.tick();
          break;
        case "leave":
          screen.leave();
          break;
        case "openPlayer":
          player.open(files.file(args.getString(0)));
          callback.invoke(success(player.status()));
          return;
        case "startPlayer":
          player.start();
          callback.invoke(success(player.status()));
          return;
        case "pausePlayer":
          player.pause();
          callback.invoke(success(player.status()));
          return;
        case "seekPlayer":
          player.seek(args.getDouble(0));
          callback.invoke(success(player.status()));
          return;
        case "setPlayerSpeed":
          player.setSpeed((float) args.getDouble(0));
          callback.invoke(success(player.status()));
          return;
        case "playerStatus":
          callback.invoke(success(player.status()));
          return;
        case "closePlayer":
          player.close();
          break;
        default:
          throw new IllegalArgumentException("Unknown method " + method);
      }
      callback.invoke(success(null));
    } catch (Exception error) {
      callback.invoke(failure(error));
    }
  }

  private <Value> void reply(Callback callback, Work<Value> work) {
    disk.execute(() -> {
      try {
        callback.invoke(success(work.run()));
      } catch (Exception error) {
        callback.invoke(failure(error));
      }
    });
  }

  private void finish(Callback callback, Work<?> work) {
    disk.execute(() -> {
      try {
        work.run();
        callback.invoke((Object) null);
      } catch (Exception error) {
        callback.invoke(messageOf(error));
      }
    });
  }

  private static String success(Object value) {
    return json("value", value == null ? JSONObject.NULL : value);
  }

  private static String failure(Exception error) {
    return json("error", messageOf(error));
  }

  private static String json(String name, Object value) {
    try {
      return new JSONObject().put(name, value).toString();
    } catch (JSONException error) {
      throw new IllegalArgumentException(error);
    }
  }

  private static String messageOf(Exception error) {
    return error.getMessage() == null ? error.toString() : error.getMessage();
  }

  private static Activity activityOf(Context context) {
    Context current = context;
    while (!(current instanceof Activity)) current = ((ContextWrapper) current).getBaseContext();
    return (Activity) current;
  }
}
