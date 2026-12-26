package dev.h82.plaud.lynx;

import android.annotation.SuppressLint;
import android.bluetooth.BluetoothDevice;
import android.bluetooth.BluetoothGatt;
import android.bluetooth.BluetoothGattCallback;
import android.bluetooth.BluetoothGattCharacteristic;
import android.bluetooth.BluetoothGattDescriptor;
import android.bluetooth.BluetoothGattService;
import android.bluetooth.BluetoothProfile;
import android.content.Context;
import android.os.Build;
import android.os.Handler;
import android.util.Base64;
import java.util.HashMap;
import java.util.Map;
import java.util.UUID;
import org.json.JSONArray;
import org.json.JSONException;

/** One connection with one operation at a time. Callbacks of the system move to the main thread. */
@SuppressLint("MissingPermission")
@SuppressWarnings("deprecation")
final class GattConnection extends BluetoothGattCallback {
  interface Owner {
    void onValue(int subscription, byte[] data);

    void onLost(String error);

    void onEnd(GattConnection connection);
  }

  private static final UUID CLIENT_CONFIGURATION =
      UUID.fromString("00002902-0000-1000-8000-00805f9b34fb");
  private static final long DISCONNECT_TIMEOUT_MS = 2_000;

  private final Handler handler;
  private final Owner owner;
  private final Map<BluetoothGattCharacteristic, Integer> subscriptions = new HashMap<>();
  private BluetoothGatt gatt;
  private Reply connectReply;
  private Reply disconnectReply;
  private Reply operation;
  private String operationMethod;
  private boolean isClosed;
  private final Runnable timeout = () -> lose("The connection attempt took too long", null);
  private final Runnable forcedEnd = this::close;

  GattConnection(Handler handler, Owner owner) {
    this.handler = handler;
    this.owner = owner;
  }

  void open(Context context, BluetoothDevice device, long timeoutMs, Reply reply) {
    connectReply = reply;
    handler.postDelayed(timeout, timeoutMs);
    gatt = device.connectGatt(context, false, this, BluetoothDevice.TRANSPORT_LE);
    if (gatt == null) lose("The connection could not start", null);
  }

  void run(String method, JSONArray args, Reply reply) throws JSONException {
    if (method.equals("disconnect")) {
      disconnect(reply);
      return;
    }
    if (connectReply != null || operation != null) {
      reply.fail("Another operation is running", null);
      return;
    }
    operation = reply;
    operationMethod = method;
    try {
      if (!start(method, args)) finish("The operation " + method + " could not start", null, null);
    } catch (RuntimeException | JSONException error) {
      operation = null;
      throw error;
    }
  }

  private boolean start(String method, JSONArray args) throws JSONException {
    switch (method) {
      case "discover":
        return gatt.discoverServices();
      case "requestMtu":
        return gatt.requestMtu(args.getInt(1));
      case "write":
        return write(characteristic(args), Base64.decode(args.getString(3), Base64.DEFAULT));
      case "subscribe": {
        BluetoothGattCharacteristic characteristic = characteristic(args);
        subscriptions.put(characteristic, args.getInt(3));
        return configure(characteristic, true);
      }
      case "unsubscribe": {
        BluetoothGattCharacteristic characteristic = characteristic(args);
        subscriptions.remove(characteristic);
        return configure(characteristic, false);
      }
      default:
        throw new IllegalArgumentException("Unknown method " + method);
    }
  }

  private BluetoothGattCharacteristic characteristic(JSONArray args) throws JSONException {
    BluetoothGattService service = gatt.getService(UUID.fromString(args.getString(1)));
    BluetoothGattCharacteristic characteristic =
        service == null ? null : service.getCharacteristic(UUID.fromString(args.getString(2)));
    if (characteristic == null) throw new IllegalArgumentException("The device lacks a characteristic");
    return characteristic;
  }

  private boolean write(BluetoothGattCharacteristic characteristic, byte[] data) {
    int type = BluetoothGattCharacteristic.WRITE_TYPE_DEFAULT;
    if (Build.VERSION.SDK_INT >= 33) {
      return gatt.writeCharacteristic(characteristic, data, type) == BluetoothGatt.GATT_SUCCESS;
    }
    characteristic.setWriteType(type);
    return characteristic.setValue(data) && gatt.writeCharacteristic(characteristic);
  }

  private boolean configure(BluetoothGattCharacteristic characteristic, boolean isOn) {
    BluetoothGattDescriptor descriptor = characteristic.getDescriptor(CLIENT_CONFIGURATION);
    if (descriptor == null || !gatt.setCharacteristicNotification(characteristic, isOn)) return false;
    boolean canNotify =
        (characteristic.getProperties() & BluetoothGattCharacteristic.PROPERTY_NOTIFY) != 0;
    byte[] value = !isOn ? BluetoothGattDescriptor.DISABLE_NOTIFICATION_VALUE
        : canNotify ? BluetoothGattDescriptor.ENABLE_NOTIFICATION_VALUE
        : BluetoothGattDescriptor.ENABLE_INDICATION_VALUE;
    if (Build.VERSION.SDK_INT >= 33) {
      return gatt.writeDescriptor(descriptor, value) == BluetoothGatt.GATT_SUCCESS;
    }
    return descriptor.setValue(value) && gatt.writeDescriptor(descriptor);
  }

  private void disconnect(Reply reply) {
    disconnectReply = reply;
    owner.onEnd(this);
    failOpenCalls("The connection is closed", null);
    gatt.disconnect();
    handler.postDelayed(forcedEnd, DISCONNECT_TIMEOUT_MS);
  }

  /** Ends the connection for a reason outside of this app. */
  void lose(String error, Integer status) {
    if (isClosed) return;
    boolean wasOpen = connectReply == null && disconnectReply == null;
    close();
    failOpenCalls(error, status);
    if (wasOpen) owner.onLost(error);
  }

  void close() {
    if (isClosed) return;
    isClosed = true;
    handler.removeCallbacks(timeout);
    handler.removeCallbacks(forcedEnd);
    if (gatt != null) {
      gatt.disconnect();
      gatt.close();
    }
    owner.onEnd(this);
    if (disconnectReply != null) disconnectReply.succeed(null);
  }

  private void failOpenCalls(String error, Integer status) {
    Reply[] open = {connectReply, operation};
    connectReply = null;
    operation = null;
    for (Reply reply : open) if (reply != null) reply.fail(error, status);
  }

  private void finish(String error, Integer status, Object value) {
    if (operation == null) return;
    Reply reply = operation;
    operation = null;
    if (error == null) reply.succeed(value);
    else reply.fail(error, status);
  }

  /** Ignores news that no running operation asked for, such as an MTU that the device chose. */
  private void finishLater(String method, int status, Object value) {
    handler.post(() -> {
      if (operation == null || !operationMethod.endsWith(method)) return;
      if (status == BluetoothGatt.GATT_SUCCESS) finish(null, null, value);
      else finish("The operation " + method + " failed with status " + status, status, null);
    });
  }

  @Override
  public void onConnectionStateChange(BluetoothGatt changed, int status, int newState) {
    handler.post(() -> {
      if (isClosed) return;
      if (status != BluetoothGatt.GATT_SUCCESS || newState == BluetoothProfile.STATE_DISCONNECTED) {
        lose("The connection ended with status " + status, status);
      } else if (newState == BluetoothProfile.STATE_CONNECTED && connectReply != null) {
        handler.removeCallbacks(timeout);
        Reply reply = connectReply;
        connectReply = null;
        reply.succeed(PlaudBleModule.json("canRequestMtu", true));
      }
    });
  }

  @Override
  public void onServicesDiscovered(BluetoothGatt changed, int status) {
    finishLater("discover", status, null);
  }

  @Override
  public void onMtuChanged(BluetoothGatt changed, int mtu, int status) {
    finishLater("requestMtu", status, mtu);
  }

  @Override
  public void onCharacteristicWrite(
      BluetoothGatt changed, BluetoothGattCharacteristic characteristic, int status) {
    finishLater("write", status, null);
  }

  @Override
  public void onDescriptorWrite(BluetoothGatt changed, BluetoothGattDescriptor descriptor, int status) {
    finishLater("subscribe", status, null);
  }

  /** Android calls this one before version 13. */
  @Override
  public void onCharacteristicChanged(
      BluetoothGatt changed, BluetoothGattCharacteristic characteristic) {
    onCharacteristicChanged(changed, characteristic, characteristic.getValue());
  }

  @Override
  public void onCharacteristicChanged(
      BluetoothGatt changed, BluetoothGattCharacteristic characteristic, byte[] data) {
    handler.post(() -> {
      Integer subscription = subscriptions.get(characteristic);
      if (subscription != null && !isClosed) owner.onValue(subscription, data);
    });
  }
}
