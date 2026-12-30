package dev.h82.plaud

import android.Manifest
import android.bluetooth.BluetoothAdapter
import android.bluetooth.le.ScanCallback
import android.bluetooth.le.ScanFilter
import android.bluetooth.le.ScanRecord
import android.bluetooth.le.ScanResult
import android.bluetooth.le.ScanSettings
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.mockito.ArgumentCaptor
import org.mockito.ArgumentMatchers.any
import org.mockito.ArgumentMatchers.anyList
import org.mockito.ArgumentMatchers.eq
import org.mockito.Mockito.mock
import org.mockito.Mockito.mockStatic
import org.mockito.Mockito.times
import org.mockito.Mockito.verify
import org.mockito.Mockito.verifyNoInteractions
import org.mockito.Mockito.`when`
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
@OptIn(ExperimentalCoroutinesApi::class)
class AndroidBleDiscoveryTest {
    private val radio = AndroidBleTestRadio()

    @Test
    @Config(sdk = [30])
    fun requiresFineLocationOnAndroid30() = runTest {
        assertEquals(listOf(Manifest.permission.ACCESS_FINE_LOCATION), radio.ble.requiredPermissions)
        val scan = launch { radio.ble.scan().collect {} }
        runCurrent()
        verify(radio.scanner).startScan(anyList(), any(), scanCallbacks.capture())
        scan.cancelAndJoin()
        verify(radio.scanner).stopScan(scanCallbacks.value)
    }

    @Test
    fun requiresScanAndConnectOnAndroid34() = runTest {
        assertEquals(
            listOf(Manifest.permission.BLUETOOTH_SCAN, Manifest.permission.BLUETOOTH_CONNECT),
            radio.ble.requiredPermissions,
        )
        radio.setPermission(Manifest.permission.ACCESS_FINE_LOCATION, false)
        val scan = launch { radio.ble.scan().collect {} }
        runCurrent()
        verify(radio.scanner).startScan(anyList(), any(), scanCallbacks.capture())
        scan.cancelAndJoin()
        verify(radio.scanner).stopScan(scanCallbacks.value)
    }

    @Test
    fun neverStartsScanningWhenPermissionIsDenied() = runTest {
        for (permission in radio.ble.requiredPermissions) {
            radio.setPermission(permission, false)
            assertEquals(BleAvailability.PERMISSION_REQUIRED, scanFailure().availability)
            radio.setPermission(permission, true)
        }
        verifyNoInteractions(radio.scanner)
    }

    @Test
    fun reportsBluetoothOffWithoutStartingScan() = runTest {
        radio.setPowered(false)
        val scan = launch { radio.ble.scan().collect {} }
        runCurrent()
        assertEquals(BleAvailability.BLUETOOTH_OFF, radio.ble.availability())
        verifyNoInteractions(radio.scanner)
        scan.cancelAndJoin()
        val receiver = stateReceiver()
        verify(radio.context).unregisterReceiver(receiver)
    }

    @Test
    fun reportsPermissionRequiredWhenUnauthorized() {
        radio.setPermission(Manifest.permission.BLUETOOTH_CONNECT, false)
        assertEquals(BleAvailability.PERMISSION_REQUIRED, radio.ble.availability())
        verifyNoInteractions(radio.scanner)
    }

    @Test
    fun reportsUnsupportedWithoutStartingScan() = runTest {
        radio.setSupported(false)
        assertEquals(BleAvailability.UNSUPPORTED, radio.ble.availability())
        assertEquals(BleAvailability.UNSUPPORTED, scanFailure().availability)
        verifyNoInteractions(radio.scanner)
    }

    @Test
    fun deliversOnlySupportedAdvertisementsUntilCancelled() = runTest {
        val nearby = mutableListOf<NearbyNotePro>()
        val scan = launch { radio.ble.scan().collect { nearby += it } }
        runCurrent()
        val callback = startedScan()
        val supported = manufacturerData(20)
        val old = manufacturerData(19)
        val advertisement = Advertisement("8810000000000001", 881u, 67585u, true)
        // Substitute the native parser on the host JVM and exercise its Android input and output.
        mockStatic(Class.forName("dev.h82.plaud.Plaud_sdkKt")).use { parser ->
            parser.`when`<Advertisement?> { notePro(supported) }.thenReturn(advertisement)
            callback.onScanResult(ScanSettings.CALLBACK_TYPE_ALL_MATCHES, scanResult(null))
            callback.onBatchScanResults(mutableListOf(scanResult(old), scanResult(supported)))
            runCurrent()

            parser.verify { notePro(old) }
            parser.verify { notePro(supported) }
            parser.verifyNoMoreInteractions()
            val found = nearby.single()
            assertEquals(advertisement, found.advertisement)
            assertEquals(radio.device, found.device)
            assertArrayEquals(supported, found.manufacturerData)
            found.manufacturerData[0] = 0
            assertArrayEquals(supported, found.manufacturerData)

            scan.cancelAndJoin()
            callback.onScanResult(ScanSettings.CALLBACK_TYPE_ALL_MATCHES, scanResult(supported))
            callback.onScanFailed(ScanCallback.SCAN_FAILED_INTERNAL_ERROR)
            runCurrent()
            assertEquals(1, nearby.size)
            verify(radio.scanner).stopScan(callback)
            val receiver = stateReceiver()
            verify(radio.context).unregisterReceiver(receiver)
        }
    }

    @Test
    fun restartsOnceAfterBluetoothPowerCycles() = runTest {
        val scan = launch { radio.ble.scan().collect {} }
        runCurrent()
        val initial = startedScan()
        val receiver = stateReceiver()

        broadcastPower(receiver, BluetoothAdapter.STATE_TURNING_OFF)
        broadcastPower(receiver, BluetoothAdapter.STATE_OFF)
        runCurrent()
        assertEquals(BleAvailability.BLUETOOTH_OFF, radio.ble.availability())
        verify(radio.scanner).stopScan(initial)
        initial.onScanFailed(ScanCallback.SCAN_FAILED_INTERNAL_ERROR)

        broadcastPower(receiver, BluetoothAdapter.STATE_ON)
        broadcastPower(receiver, BluetoothAdapter.STATE_ON)
        runCurrent()
        val restarted = startedScan(2)
        assertTrue(initial !== restarted)
        initial.onScanFailed(ScanCallback.SCAN_FAILED_INTERNAL_ERROR)
        runCurrent()
        assertTrue(scan.isActive)

        scan.cancelAndJoin()
        verify(radio.scanner).stopScan(restarted)
        verify(radio.context).unregisterReceiver(receiver)
    }

    @Test
    fun startsWhenBluetoothTurnsOnLater() = runTest {
        radio.setPowered(false)
        val scan = launch { radio.ble.scan().collect {} }
        runCurrent()
        verifyNoInteractions(radio.scanner)
        val receiver = stateReceiver()

        broadcastPower(receiver, BluetoothAdapter.STATE_TURNING_ON)
        runCurrent()
        verifyNoInteractions(radio.scanner)
        broadcastPower(receiver, BluetoothAdapter.STATE_ON)
        runCurrent()

        val callback = startedScan()
        scan.cancelAndJoin()
        verify(radio.scanner).stopScan(callback)
        verify(radio.context).unregisterReceiver(receiver)
    }

    private val scanCallbacks = ArgumentCaptor.forClass(ScanCallback::class.java)

    private fun startedScan(count: Int = 1): ScanCallback {
        val filters = ArgumentCaptor.captor<List<ScanFilter>>()
        verify(radio.scanner, times(count)).startScan(filters.capture(), any(), scanCallbacks.capture())
        assertEquals(0x005d, filters.value.single().manufacturerId)
        return scanCallbacks.value
    }

    private fun stateReceiver(): BroadcastReceiver {
        val receivers = ArgumentCaptor.forClass(BroadcastReceiver::class.java)
        val filters = ArgumentCaptor.forClass(IntentFilter::class.java)
        verify(radio.context).registerReceiver(receivers.capture(), filters.capture(), eq(Context.RECEIVER_EXPORTED))
        assertTrue(filters.value.hasAction(BluetoothAdapter.ACTION_STATE_CHANGED))
        return receivers.value
    }

    private fun broadcastPower(receiver: BroadcastReceiver, state: Int) {
        radio.setPowered(state == BluetoothAdapter.STATE_ON)
        receiver.onReceive(
            radio.context,
            Intent(BluetoothAdapter.ACTION_STATE_CHANGED).putExtra(BluetoothAdapter.EXTRA_STATE, state),
        )
    }

    private suspend fun scanFailure(): BleUnavailableException {
        val error = runCatching { radio.ble.scan().first() }.exceptionOrNull()
        assertTrue("Expected a BLE availability error, got $error", error is BleUnavailableException)
        return error as BleUnavailableException
    }

    private fun scanResult(manufacturer: ByteArray?): ScanResult {
        val result = mock(ScanResult::class.java)
        `when`(result.device).thenReturn(radio.device)
        if (manufacturer != null) {
            val record = mock(ScanRecord::class.java)
            `when`(record.getManufacturerSpecificData(0x005d)).thenReturn(manufacturer.copyOfRange(2, manufacturer.size))
            `when`(result.scanRecord).thenReturn(record)
        }
        return result
    }

    private fun manufacturerData(protocol: Int) = byteArrayOf(
        0x5d, 0, 2, 0x71, 3, 4, 0x56, 1, 8, 1, 8, 0x88.toByte(), 0x10, 0, 0, 0, 0, 0, 1, 2,
        protocol.toByte(), 0, 1, 1, 1,
    )
}
