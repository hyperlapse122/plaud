package dev.h82.plaud.testing

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import dev.h82.plaud.DeviceStatus
import dev.h82.plaud.Gatt
import dev.h82.plaud.LiveAudio
import dev.h82.plaud.PlaudClient
import dev.h82.plaud.PlaudException
import dev.h82.plaud.notePro
import java.io.File
import java.nio.file.Files
import java.util.concurrent.CountDownLatch
import java.util.concurrent.ExecutionException
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import org.json.JSONObject
import org.json.JSONTokener
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class RecorderIntegrationTest {
    @Test
    fun localRecorderReportsButtonEventsAndPreservesVerifiedCopies() = withClient { client ->
        TestLink.local("""{"recordingSeconds":[3,8],"now":1700000300000}""").use { link ->
            try {
                val status = client.connectTest(TestGatt(link))
                assertEquals(82u, status.battery)
                assertEquals(2, client.recordings().size)
                assertEquals("idle", status.phase)

                val original = client.recordings().first()
                assertThrows(PlaudException::class.java) { client.deleteFromDevice(original.sessionId) }
                assertTrue(client.recordings().any { it.sessionId == original.sessionId && it.onDevice })
                control(link.command("press_record", "{}"))
                assertEquals("recording", waitForPhase(client, "recording").phase)
                control(link.command("advance_time", """{"milliseconds":6000}"""))
                val batchHeaders = mutableListOf<String>()
                client.monitorLive(object : LiveAudio {
                    override fun play(ogg: ByteArray): Boolean {
                        batchHeaders.add(ogg.take(4).toByteArray().decodeToString())
                        return batchHeaders.size < 3
                    }
                })
                assertEquals(listOf("OggS", "OggS", "OggS"), batchHeaders)
                assertEquals("paused", client.pauseRecording().phase)
                assertEquals("recording", client.resumeRecording().phase)
                control(link.command("press_record", "{}"))
                assertEquals("idle", waitForPhase(client, "idle").phase)

                client.autoSync()
                val stored = client.recordings().first { it.sessionId == original.sessionId }
                val path = checkNotNull(stored.playbackPath)
                assertTrue(stored.downloaded)
                assertTrue(File(path).isFile)
                assertTrue(stored.sessionId in client.deletable())
                client.deleteFromDevice(stored.sessionId)
                assertFalse(client.recordings().first { it.sessionId == stored.sessionId }.onDevice)

                client.rename(stored.sessionId, "Verified audio")
                client.trash(stored.sessionId)
                assertTrue(client.recordings().first { it.sessionId == stored.sessionId }.trashed)
                client.restore(stored.sessionId)
                val restored = client.recordings().first { it.sessionId == stored.sessionId }
                assertEquals("Verified audio", restored.title)
                assertNotNull(restored.playbackPath)
                client.trash(stored.sessionId)
                client.emptyTrash()
                assertFalse(client.recordings().any { it.sessionId == stored.sessionId })
            } finally {
                client.disconnect()
            }
        }
    }

    @Test
    fun cancelledDownloadKeepsItsPartialCopyAndResumes() = withClient { client ->
        TestLink.local("""{"recordingSeconds":[60]}""").use { link ->
            val underlying = TestGatt(link)
            val partialArrived = CountDownLatch(1)
            val continueReading = CountDownLatch(1)
            val gate = AtomicBoolean(true)
            val transport = object : Gatt by underlying {
                override fun receive(timeoutMs: UInt): ByteArray? {
                    val progress = client.progress()
                    if (progress != null && progress.received in 1u until progress.total && gate.compareAndSet(true, false)) {
                        partialArrived.countDown()
                        check(continueReading.await(10, TimeUnit.SECONDS))
                    }
                    return underlying.receive(timeoutMs)
                }
            }
            client.connectTest(transport)
            val worker = Executors.newSingleThreadExecutor()
            try {
                val recording = client.recordings().single()
                val interrupted = worker.submit { client.download(recording.sessionId) }
                assertTrue("The first download reached a partial offset.", partialArrived.await(10, TimeUnit.SECONDS))
                client.cancel()
                continueReading.countDown()
                val failure = assertThrows(ExecutionException::class.java) { interrupted.get(10, TimeUnit.SECONDS) }
                assertTrue(failure.cause is PlaudException.Cancelled)
                val partial = client.recordings().single()
                assertTrue(partial.partialBytes in 1u until partial.size)
                assertFalse(partial.downloaded)
                client.download(partial.sessionId)
                assertTrue(client.recordings().single().downloaded)
                assertEquals(0u, client.recordings().single().partialBytes)
            } finally {
                continueReading.countDown()
                worker.shutdownNow()
                client.disconnect()
            }
        }
    }

    @Test
    fun externalBridgeReportsChangesAndReconnectsWithANewGattLink() = withClient { client ->
        val args = InstrumentationRegistry.getArguments()
        val url = args.getString("gattUrl")
        val token = args.getString("gattToken")
        assumeTrue("Run with gattUrl and gattToken.", !url.isNullOrBlank() && !token.isNullOrBlank())
        val endpoint = checkNotNull(url)
        val credential = checkNotNull(token)
        Bridge(endpoint, credential).use { bridge ->
            control(bridge.status())
            val data = bridge.scan(5_000u, object : ScanObserver {
                override fun unavailable() = Unit
            })
            assertEquals(67585u, notePro(data)?.versionCode)
            TestLink.remote(endpoint, credential).use { first ->
                try {
                    client.connectTest(TestGatt(first))
                    val result = control(bridge.command("add_recording", """{"seconds":2}"""))
                    val id = (result as JSONObject).getLong("sessionId").toUInt()
                    assertTrue(client.recordings().any { it.sessionId == id && it.onDevice })
                    control(bridge.command("set_battery", """{"level":61}"""))
                    assertEquals(61u, client.refresh().battery)
                    control(bridge.command("drop_link", "{}"))
                    assertThrows(PlaudException.Disconnected::class.java) { client.refresh() }
                } finally {
                    client.disconnect()
                }
            }
            TestLink.remote(endpoint, credential).use { second ->
                try {
                    assertEquals(61u, client.connectTest(TestGatt(second)).battery)
                } finally {
                    client.disconnect()
                }
            }
        }
    }

    @Test
    fun renodeGuestUART() {
        val args = InstrumentationRegistry.getArguments()
        val url = args.getString("renodeUrl")
        val token = args.getString("renodeToken")
        assumeTrue("Run the separate Renode guest check in docs/renode.md.", url != null && token != null)
        val challenge = checkNotNull(args.getString("renodeChallenge")).toUShort().toInt()
        TestLink.remote(checkNotNull(url), checkNotNull(token)).use { link ->
            try {
                val bytes = listOf(challenge shr 8, challenge and 255)
                for ((index, byte) in bytes.withIndex()) {
                    assertTrue(link.write(byteArrayOf(byte.toByte())))
                    val expected = byteArrayOf((index + 1).toByte(), (byte xor 0xa5).toByte())
                    assertArrayEquals(expected, link.receive(5000u))
                }
            } finally {
                link.disconnect()
            }
        }
    }

    private fun control(result: String): Any? {
        val response = JSONTokener(result).nextValue()
        assertFalse(result, response is JSONObject && response.has("error"))
        return response
    }

    private fun waitForPhase(client: PlaudClient, phase: String): DeviceStatus {
        val deadline = System.nanoTime() + 5_000_000_000
        do {
            val status = client.poll(250u)
            if (status?.phase == phase) return status
        } while (System.nanoTime() < deadline)
        error("The recorder did not reach phase $phase.")
    }

    private fun withClient(body: (PlaudClient) -> Unit) {
        val cache = InstrumentationRegistry.getInstrumentation().targetContext.cacheDir
        val root = Files.createTempDirectory(cache.toPath(), "plaud-integration-").toFile()
        try {
            PlaudClient(root.absolutePath).use(body)
        } finally {
            root.deleteRecursively()
        }
    }
}
