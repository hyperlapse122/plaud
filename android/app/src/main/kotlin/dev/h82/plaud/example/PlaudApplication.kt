package dev.h82.plaud.example

import android.app.Application
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import androidx.core.content.FileProvider

class PlaudApplication : Application() {
    internal val session by lazy { PlaudSession(this) }
}

class SharingProvider : FileProvider()

class ConnectionService : Service() {
    private val session get() = (application as PlaudApplication).session

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == ACTION_DISCONNECT) {
            session.disconnect()
            stopSelf()
            return START_NOT_STICKY
        }
        val manager = getSystemService(NotificationManager::class.java)
        manager.createNotificationChannel(
            NotificationChannel(CHANNEL, getString(R.string.connection), NotificationManager.IMPORTANCE_LOW),
        )
        val openApp = PendingIntent.getActivity(
            this, 0, Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val disconnect = PendingIntent.getService(
            this, 1, Intent(this, ConnectionService::class.java).setAction(ACTION_DISCONNECT),
            PendingIntent.FLAG_IMMUTABLE,
        )
        val notification = Notification.Builder(this, CHANNEL)
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle(getString(R.string.running_notification))
            .setContentIntent(openApp)
            .addAction(Notification.Action.Builder(null, getString(R.string.disconnect), disconnect).build())
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .build()
        try {
            if (Build.VERSION.SDK_INT >= 29) {
                startForeground(NOTIFICATION, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE)
            } else {
                startForeground(NOTIFICATION, notification)
            }
            session.foregroundServiceChanged(true)
        } catch (_: SecurityException) {
            session.foregroundServiceChanged(false)
            stopSelf()
        }
        return START_NOT_STICKY
    }

    override fun onDestroy() {
        session.foregroundServiceChanged(false)
        super.onDestroy()
    }

    private companion object {
        const val NOTIFICATION = 1
        const val CHANNEL = "note-pro-connection"
        const val ACTION_DISCONNECT = "dev.h82.plaud.example.DISCONNECT"
    }
}
