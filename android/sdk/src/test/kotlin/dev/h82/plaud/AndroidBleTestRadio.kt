package dev.h82.plaud

import android.Manifest
import android.bluetooth.BluetoothAdapter
import android.bluetooth.BluetoothDevice
import android.bluetooth.BluetoothManager
import android.bluetooth.le.BluetoothLeScanner
import android.content.Context
import android.content.pm.PackageManager
import android.location.LocationManager
import org.mockito.Mockito.mock
import org.mockito.Mockito.`when`

internal class AndroidBleTestRadio {
    val context: Context = mock(Context::class.java)
    val adapter: BluetoothAdapter = mock(BluetoothAdapter::class.java)
    val scanner: BluetoothLeScanner = mock(BluetoothLeScanner::class.java)
    val device: BluetoothDevice = mock(BluetoothDevice::class.java)
    val ble: AndroidBle

    init {
        val manager = mock(BluetoothManager::class.java)
        val packageManager = mock(PackageManager::class.java)
        val location = mock(LocationManager::class.java)
        `when`(context.applicationContext).thenReturn(context)
        `when`(context.getSystemService(BluetoothManager::class.java)).thenReturn(manager)
        `when`(context.getSystemService(LocationManager::class.java)).thenReturn(location)
        `when`(context.packageManager).thenReturn(packageManager)
        `when`(manager.adapter).thenReturn(adapter)
        `when`(location.isLocationEnabled).thenReturn(true)
        `when`(adapter.bluetoothLeScanner).thenReturn(scanner)
        setSupported(true)
        setPowered(true)
        setPermission(Manifest.permission.ACCESS_FINE_LOCATION, true)
        setPermission(Manifest.permission.BLUETOOTH_SCAN, true)
        setPermission(Manifest.permission.BLUETOOTH_CONNECT, true)
        ble = AndroidBle(context)
    }

    fun setSupported(supported: Boolean) {
        `when`(context.packageManager.hasSystemFeature(PackageManager.FEATURE_BLUETOOTH_LE)).thenReturn(supported)
    }

    fun setPowered(powered: Boolean) {
        `when`(adapter.isEnabled).thenReturn(powered)
    }

    fun setPermission(permission: String, granted: Boolean) {
        val result = if (granted) PackageManager.PERMISSION_GRANTED else PackageManager.PERMISSION_DENIED
        `when`(context.checkSelfPermission(permission)).thenReturn(result)
    }
}
