package dev.h82.plaud.example

import android.app.Application
import android.content.Intent
import dev.h82.plaud.Advertisement
import dev.h82.plaud.AndroidBle
import dev.h82.plaud.BleAvailability
import dev.h82.plaud.Gatt
import dev.h82.plaud.PlaudClient
import java.io.File
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map

internal class RecorderCandidate(
    val advertisement: Advertisement,
    val manufacturerData: ByteArray,
    val open: suspend () -> Gatt,
)

internal interface SessionEnvironment {
    val secrets: AccountStore
    val requiredPermissions: List<String>
    fun availability(): BleAvailability
    fun scan(): Flow<RecorderCandidate>
    fun retainConnection(retain: Boolean)
    fun client(source: Source): PlaudClient
}

internal class PhoneEnvironment(private val app: Application) : SessionEnvironment {
    private val radio = AndroidBle(app)
    override val secrets = SecretStore(app)
    override val requiredPermissions get() = radio.requiredPermissions
    override fun availability() = radio.availability()
    override fun scan() = radio.scan().map { device ->
        RecorderCandidate(device.advertisement, device.manufacturerData) { radio.open(device) }
    }

    override fun retainConnection(retain: Boolean) {
        val service = Intent(app, ConnectionService::class.java)
        if (retain) app.startForegroundService(service) else app.stopService(service)
    }

    override fun client(source: Source): PlaudClient {
        val directory = when (source) {
            Source.REAL -> File(app.filesDir, "plaud")
            Source.LOCAL -> File(app.noBackupFilesDir, "simulation")
            Source.REMOTE -> File(app.noBackupFilesDir, "bridge")
        }
        check(directory.isDirectory || directory.mkdirs())
        return PlaudClient(directory.absolutePath)
    }
}
