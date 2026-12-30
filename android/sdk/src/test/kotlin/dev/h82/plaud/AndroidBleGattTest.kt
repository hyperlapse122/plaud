package dev.h82.plaud

import android.bluetooth.BluetoothDevice
import android.bluetooth.BluetoothGatt
import android.bluetooth.BluetoothGattCallback
import android.bluetooth.BluetoothGattCharacteristic
import android.bluetooth.BluetoothGattDescriptor
import android.bluetooth.BluetoothGattService
import android.bluetooth.BluetoothProfile
import android.bluetooth.BluetoothStatusCodes
import android.os.Build
import java.io.IOException
import java.util.UUID
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.currentTime
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.mockito.ArgumentMatchers.any
import org.mockito.ArgumentMatchers.eq
import org.mockito.Mockito.mock
import org.mockito.Mockito.verify
import org.mockito.Mockito.`when`
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
@OptIn(ExperimentalCoroutinesApi::class)
@Suppress("DEPRECATION")
class AndroidBleGattTest {
    private val radio = AndroidBleTestRadio()
    private val nearby = NearbyNotePro(Advertisement("test", 881u, 67585u, true), byteArrayOf(), radio.device)
    private val attempts = mutableListOf<NativeGatt>()

    @Test
    fun failsImmediatelyForAttStatus8() = runTest {
        connectWith(8, BluetoothGatt.GATT_SUCCESS)
        assertEquals("The Bluetooth connection failed (8).", openFailure().message)
        assertEquals(1, attempts.size)
        assertEquals(0L, currentTime)
        attempts.single().verifyClosed()
    }

    @Test
    fun failsImmediatelyWhenConnectGattReturnsNull() = runTest {
        `when`(radio.device.connectGatt(eq(radio.context), eq(false), any(), eq(BluetoothDevice.TRANSPORT_LE)))
            .thenReturn(null)
        assertEquals("Could not open the Bluetooth connection.", openFailure().message)
        assertEquals(0L, currentTime)
        verify(radio.device).connectGatt(eq(radio.context), eq(false), any(), eq(BluetoothDevice.TRANSPORT_LE))
    }

    @Test
    fun connectsOnThirdAttemptAfterStatus133() = runTest {
        connectWith(133, 133, BluetoothGatt.GATT_SUCCESS)
        val link = radio.ble.open(nearby)
        assertEquals(3, attempts.size)
        assertEquals(800L, currentTime)
        attempts.take(2).forEach { it.verifyClosed() }
        link.disconnect()
        attempts.last().verifyClosed()
    }

    @Test
    fun connectsOnThirdAttemptAfterStatus62() = runTest {
        connectWith(62, 62, BluetoothGatt.GATT_SUCCESS)
        val link = radio.ble.open(nearby)
        assertEquals(3, attempts.size)
        assertEquals(800L, currentTime)
        attempts.take(2).forEach { it.verifyClosed() }
        link.disconnect()
        attempts.last().verifyClosed()
    }

    @Test
    fun givesUpAfterSixTransientFailures() = runTest {
        connectWith(133, 133, 133, 133, 133, 133, BluetoothGatt.GATT_SUCCESS)
        assertEquals("The Bluetooth connection failed (133).", openFailure().message)
        assertEquals(6, attempts.size)
        assertEquals(2000L, currentTime)
        attempts.forEach { it.verifyClosed() }
    }

    @Test
    @Config(sdk = [30, 34])
    fun discoversSubscribesWritesReceivesAndDisconnects() = runTest {
        connectWith(BluetoothGatt.GATT_SUCCESS)
        val link = radio.ble.open(nearby)
        val native = attempts.single()
        verify(native.gatt).discoverServices()
        verify(native.gatt).requestMtu(517)
        verify(native.gatt).setCharacteristicNotification(native.notify, true)
        if (Build.VERSION.SDK_INT >= 33) {
            verify(native.gatt).writeDescriptor(native.descriptor, BluetoothGattDescriptor.ENABLE_NOTIFICATION_VALUE)
        } else {
            verify(native.gatt).writeDescriptor(native.descriptor)
            assertArrayEquals(BluetoothGattDescriptor.ENABLE_NOTIFICATION_VALUE, native.descriptor.value)
        }

        val request = byteArrayOf(1, 2, 3)
        assertTrue(link.write(request))
        if (Build.VERSION.SDK_INT >= 33) {
            verify(native.gatt).writeCharacteristic(native.writer, request, BluetoothGattCharacteristic.WRITE_TYPE_DEFAULT)
        } else {
            verify(native.gatt).writeCharacteristic(native.writer)
            assertEquals(BluetoothGattCharacteristic.WRITE_TYPE_DEFAULT, native.writer.writeType)
            assertArrayEquals(request, native.writer.value)
        }
        native.notify(byteArrayOf(9), native.writer)
        val notification = byteArrayOf(4, 5)
        native.notify(notification)
        notification[0] = 0
        assertArrayEquals(byteArrayOf(4, 5), link.receive(0u))
        assertNull(link.receive(0u))

        link.disconnect()
        link.disconnect()
        native.verifyClosed()
        native.notify(byteArrayOf(6))
        assertArrayEquals(byteArrayOf(), link.receive(0u))
        assertFalse(link.write(request))
    }

    @Test
    fun reportsPeerDisconnectAsLinkLoss() = runTest {
        connectWith(BluetoothGatt.GATT_SUCCESS)
        val link = radio.ble.open(nearby)
        val native = attempts.single()
        native.notify(byteArrayOf(4, 5))
        native.callback.onConnectionStateChange(native.gatt, 8, BluetoothProfile.STATE_DISCONNECTED)
        assertArrayEquals(byteArrayOf(), link.receive(0u))
        assertFalse(link.write(byteArrayOf(1)))
        link.disconnect()
        native.verifyClosed()
    }

    private suspend fun openFailure(): IOException {
        val error = runCatching { radio.ble.open(nearby) }.exceptionOrNull()
        assertTrue("Expected an IOException, got $error", error is IOException)
        return error as IOException
    }

    private fun connectWith(vararg statuses: Int) {
        `when`(radio.device.connectGatt(eq(radio.context), eq(false), any(), eq(BluetoothDevice.TRANSPORT_LE)))
            .thenAnswer { call ->
                val status = statuses[attempts.size]
                val native = NativeGatt(call.getArgument(2))
                attempts.add(native)
                val state = if (status == BluetoothGatt.GATT_SUCCESS) {
                    BluetoothProfile.STATE_CONNECTED
                } else {
                    BluetoothProfile.STATE_DISCONNECTED
                }
                native.callback.onConnectionStateChange(native.gatt, status, state)
                native.gatt
            }
    }

    private class NativeGatt(val callback: BluetoothGattCallback) {
        val gatt: BluetoothGatt = mock(BluetoothGatt::class.java)
        private val service = BluetoothGattService(uuid("1910"), BluetoothGattService.SERVICE_TYPE_PRIMARY)
        val notify = BluetoothGattCharacteristic(uuid("2bb0"), BluetoothGattCharacteristic.PROPERTY_NOTIFY, 0)
        val writer = BluetoothGattCharacteristic(uuid("2bb1"), BluetoothGattCharacteristic.PROPERTY_WRITE, 0)
        val descriptor = BluetoothGattDescriptor(uuid("2902"), BluetoothGattDescriptor.PERMISSION_WRITE)

        init {
            service.addCharacteristic(notify)
            service.addCharacteristic(writer)
            notify.addDescriptor(descriptor)
            `when`(gatt.discoverServices()).thenAnswer {
                callback.onServicesDiscovered(gatt, BluetoothGatt.GATT_SUCCESS)
                true
            }
            `when`(gatt.getService(service.uuid)).thenReturn(service)
            `when`(gatt.requestMtu(517)).thenAnswer {
                callback.onMtuChanged(gatt, 247, BluetoothGatt.GATT_SUCCESS)
                true
            }
            `when`(gatt.setCharacteristicNotification(notify, true)).thenReturn(true)
            if (Build.VERSION.SDK_INT >= 33) {
                `when`(gatt.writeDescriptor(eq(descriptor), any())).thenAnswer {
                    callback.onDescriptorWrite(gatt, descriptor, BluetoothGatt.GATT_SUCCESS)
                    BluetoothStatusCodes.SUCCESS
                }
                `when`(gatt.writeCharacteristic(eq(writer), any(), eq(BluetoothGattCharacteristic.WRITE_TYPE_DEFAULT)))
                    .thenAnswer {
                        callback.onCharacteristicWrite(gatt, writer, BluetoothGatt.GATT_SUCCESS)
                        BluetoothStatusCodes.SUCCESS
                    }
            } else {
                `when`(gatt.writeDescriptor(descriptor)).thenAnswer {
                    callback.onDescriptorWrite(gatt, descriptor, BluetoothGatt.GATT_SUCCESS)
                    true
                }
                `when`(gatt.writeCharacteristic(writer)).thenAnswer {
                    callback.onCharacteristicWrite(gatt, writer, BluetoothGatt.GATT_SUCCESS)
                    true
                }
            }
        }

        fun notify(data: ByteArray, characteristic: BluetoothGattCharacteristic = notify) {
            if (Build.VERSION.SDK_INT >= 33) {
                callback.onCharacteristicChanged(gatt, characteristic, data)
            } else {
                characteristic.value = data
                callback.onCharacteristicChanged(gatt, characteristic)
            }
        }

        fun verifyClosed() {
            verify(gatt).disconnect()
            verify(gatt).close()
        }

        private fun uuid(value: String): UUID = UUID.fromString("0000$value-0000-1000-8000-00805f9b34fb")
    }
}
