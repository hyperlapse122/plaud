package dev.h82.plaud

import android.Manifest
import android.annotation.SuppressLint
import android.bluetooth.BluetoothAdapter
import android.bluetooth.BluetoothDevice
import android.bluetooth.BluetoothGatt
import android.bluetooth.BluetoothGattCallback
import android.bluetooth.BluetoothGattCharacteristic
import android.bluetooth.BluetoothGattDescriptor
import android.bluetooth.BluetoothManager
import android.bluetooth.BluetoothProfile
import android.bluetooth.BluetoothStatusCodes
import android.bluetooth.le.ScanCallback
import android.bluetooth.le.ScanFilter
import android.bluetooth.le.ScanResult
import android.bluetooth.le.ScanSettings
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.location.LocationManager
import android.os.Build
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.channels.awaitClose
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.callbackFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.emptyFlow
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.isActive
import kotlinx.coroutines.runInterruptible
import java.io.IOException
import java.util.UUID
import java.util.concurrent.CompletableFuture
import java.util.concurrent.ExecutionException
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit
import java.util.concurrent.TimeoutException
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicReference

private const val COMPANY_ID = 0x005D
private const val REQUESTED_MTU = 517
private const val MINIMUM_MTU = 244
private const val NOTIFICATION_QUEUE_CAPACITY = 1024
private const val CONNECT_TIMEOUT_SECONDS = 12L
private const val CONNECT_ATTEMPTS = 6
private const val RETRY_DELAY_MS = 400L
private val TRANSIENT_CONNECT_STATUSES = setOf(62, 133, 147)
private const val OPERATION_TIMEOUT_SECONDS = 5L
private val SERVICE = bluetoothUuid("1910")
private val NOTIFY = bluetoothUuid("2bb0")
private val WRITE = bluetoothUuid("2bb1")
private val CCCD = bluetoothUuid("2902")

private fun bluetoothUuid(short: String): UUID = UUID.fromString("0000$short-0000-1000-8000-00805f9b34fb")

enum class BleAvailability { AVAILABLE, UNSUPPORTED, PERMISSION_REQUIRED, BLUETOOTH_OFF, LOCATION_OFF }

class BleUnavailableException(val availability: BleAvailability) : IOException("Bluetooth availability is $availability")

class NearbyNotePro internal constructor(
    val advertisement: Advertisement,
    private val manufacturer: ByteArray,
    internal val device: BluetoothDevice,
) {
    val manufacturerData: ByteArray get() = manufacturer.copyOf()
}

/** Discovers supported Note Pro advertisements and opens Android's GATT transport. */
@SuppressLint("MissingPermission")
class AndroidBle(context: Context) {
    private val context = context.applicationContext
    private val adapter get() = context.getSystemService(BluetoothManager::class.java)?.adapter

    val requiredPermissions: List<String> get() =
        if (Build.VERSION.SDK_INT >= 31) {
            listOf(Manifest.permission.BLUETOOTH_SCAN, Manifest.permission.BLUETOOTH_CONNECT)
        } else {
            listOf(Manifest.permission.ACCESS_FINE_LOCATION)
        }

    fun availability(): BleAvailability {
        val radio = adapter
        return when {
            radio == null || !context.packageManager.hasSystemFeature(PackageManager.FEATURE_BLUETOOTH_LE) ->
                BleAvailability.UNSUPPORTED
            requiredPermissions.any { context.checkSelfPermission(it) != PackageManager.PERMISSION_GRANTED } ->
                BleAvailability.PERMISSION_REQUIRED
            !radio.isEnabled -> BleAvailability.BLUETOOTH_OFF
            Build.VERSION.SDK_INT in 28..30 &&
                context.getSystemService(LocationManager::class.java)?.isLocationEnabled == false ->
                BleAvailability.LOCATION_OFF
            else -> BleAvailability.AVAILABLE
        }
    }

    /** Scans while Bluetooth is on. Cancel collection to stop observing and scanning. */
    @OptIn(ExperimentalCoroutinesApi::class)
    fun scan(): Flow<NearbyNotePro> = bluetoothPower().distinctUntilChanged().flatMapLatest { enabled ->
        if (enabled) scanWhileEnabled() else emptyFlow()
    }

    private fun bluetoothPower(): Flow<Boolean> = callbackFlow {
        val available = availability()
        if (available != BleAvailability.AVAILABLE && available != BleAvailability.BLUETOOTH_OFF) {
            throw BleUnavailableException(available)
        }
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) {
                if (intent.action != BluetoothAdapter.ACTION_STATE_CHANGED) return
                when (intent.getIntExtra(BluetoothAdapter.EXTRA_STATE, BluetoothAdapter.ERROR)) {
                    BluetoothAdapter.STATE_ON -> trySend(true)
                    BluetoothAdapter.STATE_TURNING_OFF, BluetoothAdapter.STATE_OFF -> trySend(false)
                }
            }
        }
        val filter = IntentFilter(BluetoothAdapter.ACTION_STATE_CHANGED)
        if (Build.VERSION.SDK_INT >= 33) {
            context.registerReceiver(receiver, filter, Context.RECEIVER_EXPORTED)
        } else {
            context.registerReceiver(receiver, filter)
        }
        trySend(adapter?.isEnabled == true)
        awaitClose { context.unregisterReceiver(receiver) }
    }

    private fun scanWhileEnabled(): Flow<NearbyNotePro> = callbackFlow {
        val scanner = when (val available = availability()) {
            BleAvailability.AVAILABLE -> adapter?.bluetoothLeScanner
            BleAvailability.BLUETOOTH_OFF -> null
            else -> throw BleUnavailableException(available)
        }
        if (scanner == null) {
            channel.close()
            return@callbackFlow
        }
        val callback = object : ScanCallback() {
            override fun onScanResult(callbackType: Int, result: ScanResult) = publish(result)

            override fun onBatchScanResults(results: MutableList<ScanResult>) {
                results.forEach(::publish)
            }

            override fun onScanFailed(errorCode: Int) {
                if (adapter?.isEnabled == true) close(IOException("Bluetooth LE scan failed ($errorCode)."))
            }

            private fun publish(result: ScanResult) {
                if (!isActive) return
                val data = result.scanRecord?.getManufacturerSpecificData(COMPANY_ID) ?: return
                val manufacturer = byteArrayOf(COMPANY_ID.toByte(), (COMPANY_ID shr 8).toByte()) + data
                val advertisement = notePro(manufacturer) ?: return
                trySend(NearbyNotePro(advertisement, manufacturer, result.device))
            }
        }
        val filter = ScanFilter.Builder().setManufacturerData(COMPANY_ID, byteArrayOf()).build()
        val settings = ScanSettings.Builder().setScanMode(ScanSettings.SCAN_MODE_LOW_LATENCY).build()
        try {
            scanner.startScan(listOf(filter), settings, callback)
        } catch (error: IllegalStateException) {
            if (adapter?.isEnabled != false) throw error
            channel.close()
            return@callbackFlow
        }
        awaitClose { runCatching { scanner.stopScan(callback) } }
    }

    /** Opens a fresh transport with notifications enabled and at least a 244-byte MTU. */
    suspend fun open(device: NearbyNotePro): Gatt {
        repeat(CONNECT_ATTEMPTS - 1) {
            try {
                return openOnce(device)
            } catch (error: GattConnectException) {
                if (error.status !in TRANSIENT_CONNECT_STATUSES) throw error
                delay(RETRY_DELAY_MS)
            }
        }
        return openOnce(device)
    }

    private suspend fun openOnce(device: NearbyNotePro): Gatt {
        requireAvailable()
        val link = AndroidGatt()
        var opened = false
        return try {
            runInterruptible(Dispatchers.IO) { link.open(context, device.device) }
            opened = true
            link
        } finally {
            if (!opened) link.disconnect()
        }
    }

    private fun requireAvailable() {
        val available = availability()
        if (available != BleAvailability.AVAILABLE) throw BleUnavailableException(available)
    }
}

private class GattConnectException(val status: Int) : IOException("The Bluetooth connection failed ($status).")

@SuppressLint("MissingPermission")
private class AndroidGatt : BluetoothGattCallback(), Gatt {
    private val native = AtomicReference<BluetoothGatt?>()
    private val closed = AtomicBoolean(false)
    private val connected = CompletableFuture<Unit>()
    private val discovered = CompletableFuture<Unit>()
    private val mtu = CompletableFuture<Int>()
    private val subscribed = CompletableFuture<Unit>()
    private val inFlight = AtomicReference<CompletableFuture<Boolean>?>()
    private val received = LinkedBlockingQueue<ByteArray>(NOTIFICATION_QUEUE_CAPACITY)
    private lateinit var writer: BluetoothGattCharacteristic

    fun open(context: Context, device: BluetoothDevice) {
        val gatt = device.connectGatt(context, false, this, BluetoothDevice.TRANSPORT_LE)
            ?: throw IOException("Could not open the Bluetooth connection.")
        native.set(gatt)
        if (closed.get()) closeNative()
        await(connected, CONNECT_TIMEOUT_SECONDS)
        if (closed.get()) throw IOException("The Bluetooth connection closed.")
        if (!gatt.discoverServices()) throw IOException("Could not discover the Note Pro service.")
        await(discovered, OPERATION_TIMEOUT_SECONDS)
        val service = gatt.getService(SERVICE) ?: throw IOException("The Note Pro service is missing.")
        val notify = service.getCharacteristic(NOTIFY) ?: throw IOException("The notification characteristic is missing.")
        writer = service.getCharacteristic(WRITE) ?: throw IOException("The write characteristic is missing.")
        val descriptor = notify.getDescriptor(CCCD) ?: throw IOException("The notification descriptor is missing.")
        if (!gatt.requestMtu(REQUESTED_MTU) || await(mtu, OPERATION_TIMEOUT_SECONDS) < MINIMUM_MTU) {
            throw IOException("The Note Pro requires a larger Bluetooth MTU.")
        }
        if (!gatt.setCharacteristicNotification(notify, true) || !enableNotifications(gatt, descriptor)) {
            throw IOException("Could not enable Note Pro notifications.")
        }
        await(subscribed, OPERATION_TIMEOUT_SECONDS)
    }

    @Suppress("DEPRECATION")
    private fun enableNotifications(gatt: BluetoothGatt, descriptor: BluetoothGattDescriptor): Boolean {
        val value = BluetoothGattDescriptor.ENABLE_NOTIFICATION_VALUE
        return if (Build.VERSION.SDK_INT >= 33) {
            gatt.writeDescriptor(descriptor, value) == BluetoothStatusCodes.SUCCESS
        } else {
            descriptor.value = value
            gatt.writeDescriptor(descriptor)
        }
    }

    override fun onConnectionStateChange(gatt: BluetoothGatt, status: Int, newState: Int) {
        if (status != BluetoothGatt.GATT_SUCCESS) {
            closeLink(GattConnectException(status))
        } else if (newState == BluetoothProfile.STATE_DISCONNECTED) {
            closeLink()
        } else if (newState == BluetoothProfile.STATE_CONNECTED) {
            connected.complete(Unit)
        }
    }

    override fun onServicesDiscovered(gatt: BluetoothGatt, status: Int) = finish(discovered, status)

    override fun onMtuChanged(gatt: BluetoothGatt, mtu: Int, status: Int) {
        if (status == BluetoothGatt.GATT_SUCCESS) this.mtu.complete(mtu)
        else this.mtu.completeExceptionally(IOException("Android could not negotiate a Bluetooth MTU ($status)."))
    }

    override fun onDescriptorWrite(gatt: BluetoothGatt, descriptor: BluetoothGattDescriptor, status: Int) {
        if (descriptor.uuid == CCCD && descriptor.characteristic.uuid == NOTIFY) finish(subscribed, status)
    }

    override fun onCharacteristicChanged(gatt: BluetoothGatt, characteristic: BluetoothGattCharacteristic, value: ByteArray) {
        if (characteristic.uuid == NOTIFY && value.isNotEmpty() && !closed.get() && !received.offer(value.copyOf())) disconnect()
    }

    @Suppress("DEPRECATION", "OVERRIDE_DEPRECATION")
    override fun onCharacteristicChanged(gatt: BluetoothGatt, characteristic: BluetoothGattCharacteristic) {
        if (Build.VERSION.SDK_INT < 33) characteristic.value?.let { onCharacteristicChanged(gatt, characteristic, it) }
    }

    override fun onCharacteristicWrite(gatt: BluetoothGatt, characteristic: BluetoothGattCharacteristic, status: Int) {
        if (characteristic.uuid == WRITE) inFlight.get()?.complete(status == BluetoothGatt.GATT_SUCCESS)
    }

    @Synchronized
    @Suppress("DEPRECATION")
    override fun write(data: ByteArray): Boolean {
        val gatt = native.get() ?: return false
        if (closed.get() || !::writer.isInitialized) return false
        val result = CompletableFuture<Boolean>()
        inFlight.set(result)
        return try {
            val type = BluetoothGattCharacteristic.WRITE_TYPE_DEFAULT
            val accepted = if (Build.VERSION.SDK_INT >= 33) {
                gatt.writeCharacteristic(writer, data, type) == BluetoothStatusCodes.SUCCESS
            } else {
                writer.writeType = type
                writer.value = data
                gatt.writeCharacteristic(writer)
            }
            if (!accepted) return false
            await(result, OPERATION_TIMEOUT_SECONDS)
        } catch (error: Exception) {
            if (error is InterruptedException) Thread.currentThread().interrupt()
            disconnect()
            false
        } finally {
            inFlight.compareAndSet(result, null)
        }
    }

    override fun receive(timeoutMs: UInt): ByteArray? {
        if (closed.get()) return byteArrayOf()
        return try {
            val packet = received.poll(timeoutMs.toLong(), TimeUnit.MILLISECONDS)
            if (closed.get()) byteArrayOf() else packet
        } catch (_: InterruptedException) {
            Thread.currentThread().interrupt()
            byteArrayOf()
        }
    }

    override fun elapsedMs(): ULong = TimeUnit.NANOSECONDS.toMillis(System.nanoTime()).toULong()

    override fun disconnect() = closeLink()

    private fun closeLink(connectError: IOException? = null) {
        if (!closed.compareAndSet(false, true)) return
        val lost = IOException("The Bluetooth connection closed.")
        connected.completeExceptionally(connectError ?: lost)
        discovered.completeExceptionally(lost)
        mtu.completeExceptionally(lost)
        subscribed.completeExceptionally(lost)
        inFlight.get()?.complete(false)
        received.clear()
        received.offer(byteArrayOf())
        closeNative()
    }

    private fun closeNative() {
        native.getAndSet(null)?.let { gatt ->
            runCatching { gatt.disconnect() }
            runCatching { gatt.close() }
        }
    }

    private fun finish(future: CompletableFuture<Unit>, status: Int) {
        if (status == BluetoothGatt.GATT_SUCCESS) future.complete(Unit)
        else future.completeExceptionally(IOException("Android Bluetooth operation failed ($status)."))
    }

    private fun <T> await(future: CompletableFuture<T>, seconds: Long): T =
        try {
            future.get(seconds, TimeUnit.SECONDS)
        } catch (error: ExecutionException) {
            val cause = error.cause
            if (cause is IOException) throw cause
            throw IOException(cause?.message, cause)
        } catch (error: TimeoutException) {
            throw IOException("The Note Pro did not answer in time.", error)
        }
}
