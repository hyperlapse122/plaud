package dev.h82.plaud.consumer

import android.app.Activity
import android.os.Bundle
import android.view.Gravity
import android.widget.TextView
import dev.h82.plaud.PlaudClient
import dev.h82.plaud.testing.TestGatt
import dev.h82.plaud.testing.TestLink
import java.io.File
import java.util.concurrent.Executors

class ConsumerActivity : Activity() {
    private val executor = Executors.newSingleThreadExecutor()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val result = TextView(this).apply {
            text = "Checking the installed Plaud packages…"
            gravity = Gravity.CENTER
            textSize = 20f
            setPadding(48, 48, 48, 48)
            accessibilityLiveRegion = TextView.ACCESSIBILITY_LIVE_REGION_POLITE
        }
        setContentView(result)
        executor.execute {
            val message = try {
                verifyDownload()
                "Plaud packages loaded\n3 seconds downloaded and verified"
            } catch (failure: Exception) {
                "Plaud package check failed\n" + failure.javaClass.simpleName
            }
            runOnUiThread { if (!isDestroyed) result.text = message }
        }
    }

    private fun verifyDownload() {
        val directory = java.nio.file.Files.createTempDirectory(cacheDir.toPath(), "consumer").toFile()
        try {
            TestLink.local("""{"recordingSeconds":[3],"batteryLevel":78}""").use { link ->
                PlaudClient(directory.absolutePath).use { client ->
                    try {
                        check(client.connectTest(TestGatt(link)).battery == 78u)
                        val id = client.recordings().single().sessionId
                        client.download(id)
                        val item = client.recordings().single()
                        check(item.seconds == 3u && File(checkNotNull(item.playbackPath)).length() > 0)
                        check(client.deletable() == listOf(id))
                    } finally {
                        client.disconnect()
                    }
                }
            }
        } finally {
            directory.deleteRecursively()
        }
    }

    override fun onDestroy() {
        executor.shutdown()
        super.onDestroy()
    }
}
