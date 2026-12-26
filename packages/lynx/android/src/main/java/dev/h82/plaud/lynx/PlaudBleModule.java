package dev.h82.plaud.lynx;

import android.Manifest;
import android.annotation.SuppressLint;
import android.app.Activity;
import android.bluetooth.BluetoothAdapter;
import android.bluetooth.BluetoothDevice;
import android.bluetooth.BluetoothManager;
import android.bluetooth.le.BluetoothLeScanner;
import android.bluetooth.le.ScanCallback;
import android.bluetooth.le.ScanResult;
import android.bluetooth.le.ScanSettings;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.ContextWrapper;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.pm.PackageManager;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;
import android.util.Base64;
import android.util.SparseArray;
import com.lynx.jsbridge.LynxMethod;
import com.lynx.jsbridge.LynxModule;
import com.lynx.react.bridge.Callback;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/** Bluetooth for the package @hyperlapse122/plaud-lynx. All state belongs to the main thread. */
@SuppressLint("MissingPermission")
public final class PlaudBleModule extends LynxModule {
  public static final String NAME = "PlaudBle";

  private final Context context;
  private final Activity activity;
  private final Handler handler = new Handler(Looper.getMainLooper());
  private final BluetoothAdapter adapter;
  private final Map<String, BluetoothDevice> devices = new HashMap<>();
  private final Map<String, byte[]> reported = new HashMap<>();
  private final Map<String, GattConnection> connections = new HashMap<>();
  private final List<Reply> accessReplies = new ArrayList<>();
  private JSONArray events = new JSONArray();
  private Reply eventReply;
  private ScanCallback scan;

  private final BroadcastReceiver stateReceiver = new BroadcastReceiver() {
    @Override
    public void onReceive(Context receiverContext, Intent intent) {
      int state = intent.getIntExtra(BluetoothAdapter.EXTRA_STATE, BluetoothAdapter.ERROR);
      if (state != BluetoothAdapter.STATE_ON && state != BluetoothAdapter.STATE_OFF) return;
      if (state == BluetoothAdapter.STATE_OFF) {
        scan = null;
        for (GattConnection connection : new ArrayList<>(connections.values())) {
          connection.lose("Bluetooth is off", null);
        }
      }
      emit(json("type", "state", "state", state()));
    }
  };

  public PlaudBleModule(Context lynxContext) {
    super(lynxContext);
    activity = activityOf(lynxContext);
    context = lynxContext.getApplicationContext();
    BluetoothManager manager = (BluetoothManager) context.getSystemService(Context.BLUETOOTH_SERVICE);
    adapter = manager == null ? null : manager.getAdapter();
    IntentFilter filter = new IntentFilter(BluetoothAdapter.ACTION_STATE_CHANGED);
    // The Bluetooth service has its own user id, so a receiver that is not exported misses it.
    if (Build.VERSION.SDK_INT >= 33) {
      context.registerReceiver(stateReceiver, filter, Context.RECEIVER_EXPORTED);
    } else {
      context.registerReceiver(stateReceiver, filter);
    }
  }

  @LynxMethod
  public void call(String method, String args, Callback callback) {
    Reply reply = new Reply(callback);
    handler.post(() -> {
      try {
        run(method, new JSONArray(args), reply);
      } catch (Exception error) {
        reply.fail(error.getMessage() == null ? error.toString() : error.getMessage(), null);
      }
    });
  }

  @Override
  public void destroy() {
    super.destroy();
    handler.post(() -> {
      stopScan();
      for (GattConnection connection : new ArrayList<>(connections.values())) connection.close();
      connections.clear();
      context.unregisterReceiver(stateReceiver);
    });
  }

  private void run(String method, JSONArray args, Reply reply) throws JSONException {
    switch (method) {
      case "requestAccess":
        requestAccess(reply);
        return;
      case "startScan":
        startScan();
        reply.succeed(null);
        return;
      case "stopScan":
        stopScan();
        reply.succeed(null);
        return;
      case "nextEvents":
        eventReply = reply;
        sendEvents();
        return;
      case "connect":
        connect(args.getString(0), args.getLong(1), reply);
        return;
      default:
        GattConnection connection = connections.get(args.getString(0));
        if (connection != null) {
          connection.run(method, args, reply);
        } else if (method.equals("disconnect")) {
          reply.succeed(null);
        } else {
          reply.fail("The device is not connected", null);
        }
    }
  }

  private String state() {
    if (adapter == null || !context.getPackageManager().hasSystemFeature(PackageManager.FEATURE_BLUETOOTH_LE)) {
      return "missing";
    }
    if (!hasPermission()) return "denied";
    return adapter.isEnabled() ? "on" : "off";
  }

  // Before Android 12, a scan needs the location permission.
  private static String[] permissions() {
    return Build.VERSION.SDK_INT >= 31
        ? new String[] {Manifest.permission.BLUETOOTH_SCAN, Manifest.permission.BLUETOOTH_CONNECT}
        : new String[] {Manifest.permission.ACCESS_FINE_LOCATION};
  }

  private boolean hasPermission() {
    for (String permission : permissions()) {
      if (context.checkSelfPermission(permission) != PackageManager.PERMISSION_GRANTED) return false;
    }
    return true;
  }

  private void requestAccess(Reply reply) {
    if (activity == null || !state().equals("denied")) {
      reply.succeed(state());
      return;
    }
    accessReplies.add(reply);
    if (accessReplies.size() > 1) return;
    PermissionFragment.request(activity, permissions(), () -> {
      for (Reply waiting : accessReplies) waiting.succeed(state());
      accessReplies.clear();
    });
  }

  private void startScan() {
    stopScan();
    BluetoothLeScanner scanner = adapter == null ? null : adapter.getBluetoothLeScanner();
    if (scanner == null) throw new IllegalStateException("Bluetooth is off");
    reported.clear();
    scan = new ScanCallback() {
      @Override
      public void onScanResult(int callbackType, ScanResult result) {
        handler.post(() -> {
          if (scan == this) report(result);
        });
      }

      @Override
      public void onScanFailed(int errorCode) {
        handler.post(() -> {
          if (scan == this) emit(json("type", "scanFailed"));
        });
      }
    };
    ScanSettings settings =
        new ScanSettings.Builder().setScanMode(ScanSettings.SCAN_MODE_LOW_LATENCY).build();
    scanner.startScan(null, settings, scan);
  }

  private void stopScan() {
    BluetoothLeScanner scanner = adapter == null ? null : adapter.getBluetoothLeScanner();
    if (scan != null && scanner != null) scanner.stopScan(scan);
    scan = null;
  }

  private void report(ScanResult result) {
    if (result.getScanRecord() == null) return;
    SparseArray<byte[]> entries = result.getScanRecord().getManufacturerSpecificData();
    BluetoothDevice device = result.getDevice();
    for (int i = 0; entries != null && i < entries.size(); i++) {
      int company = entries.keyAt(i);
      byte[] entry = entries.valueAt(i);
      byte[] data = new byte[entry.length + 2];
      data[0] = (byte) company;
      data[1] = (byte) (company >> 8);
      System.arraycopy(entry, 0, data, 2, entry.length);
      byte[] last = reported.put(device.getAddress() + company, data);
      if (Arrays.equals(last, data)) continue;
      devices.put(device.getAddress(), device);
      emit(json("type", "device", "id", device.getAddress(), "data",
          Base64.encodeToString(data, Base64.NO_WRAP)));
    }
  }

  private void connect(String id, long timeoutMs, Reply reply) {
    if (adapter == null || !adapter.isEnabled()) throw new IllegalStateException("Bluetooth is off");
    if (connections.containsKey(id)) throw new IllegalStateException("The device is already connected");
    // A scanned device knows the type of its address, which the address alone does not tell.
    BluetoothDevice device = devices.containsKey(id) ? devices.get(id) : adapter.getRemoteDevice(id);
    GattConnection connection = new GattConnection(handler, new GattConnection.Owner() {
      @Override
      public void onValue(int subscription, byte[] data) {
        emit(json("type", "value", "subscription", subscription, "data",
            Base64.encodeToString(data, Base64.NO_WRAP)));
      }

      @Override
      public void onLost(String error) {
        emit(json("type", "disconnected", "id", id, "error", error));
      }

      @Override
      public void onEnd(GattConnection ended) {
        if (connections.get(id) == ended) connections.remove(id);
      }
    });
    connections.put(id, connection);
    try {
      connection.open(context, device, timeoutMs, reply);
    } catch (RuntimeException error) {
      connection.close();
      throw error;
    }
  }

  private void emit(JSONObject event) {
    events.put(event);
    sendEvents();
  }

  private void sendEvents() {
    if (eventReply == null || events.length() == 0) return;
    Reply reply = eventReply;
    JSONArray batch = events;
    eventReply = null;
    events = new JSONArray();
    reply.succeed(batch);
  }

  static JSONObject json(Object... pairs) {
    JSONObject object = new JSONObject();
    try {
      for (int i = 0; i < pairs.length; i += 2) object.put((String) pairs[i], pairs[i + 1]);
    } catch (JSONException error) {
      throw new IllegalArgumentException(error);
    }
    return object;
  }

  private static Activity activityOf(Context context) {
    Context current = context;
    while (current instanceof ContextWrapper) {
      if (current instanceof Activity) return (Activity) current;
      current = ((ContextWrapper) current).getBaseContext();
    }
    return null;
  }
}
