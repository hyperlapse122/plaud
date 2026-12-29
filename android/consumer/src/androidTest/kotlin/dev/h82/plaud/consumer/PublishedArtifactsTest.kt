package dev.h82.plaud.consumer

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import dev.h82.plaud.testing.TestGatt
import dev.h82.plaud.testing.TestLink
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class PublishedArtifactsTest {
    @Test
    fun consumesThePublishedSdkAndTestAars() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        TestLink.local("""{"recordingSeconds":[3],"batteryLevel":78}""").use { link ->
            PublishedSdk.client(context).use { client ->
                assertEquals(78u, client.connectTest(TestGatt(link)).battery)
                assertTrue(client.recordings().any { it.onDevice })
                assertTrue(PublishedSdk.bluetooth(context).requiredPermissions.isNotEmpty())
            }
        }
    }
}
