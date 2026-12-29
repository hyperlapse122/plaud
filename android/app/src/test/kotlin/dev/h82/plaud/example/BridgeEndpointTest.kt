package dev.h82.plaud.example

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class BridgeEndpointTest {
    @Test
    fun acceptsOnlyLocalEmulatorGattEndpoints() {
        assertEquals("10.0.2.2", parseBridgeEndpoint("ws://10.0.2.2:8989/gatt")?.host)
        assertEquals("127.0.0.1", parseBridgeEndpoint("ws://127.0.0.1:8989/gatt")?.host)
        assertEquals("localhost", parseBridgeEndpoint("ws://localhost:8989/gatt")?.host)
        listOf(
            "ws://127.0.0.1:8989/wrong",
            "ws://127.0.0.1:8989/gatt?token=sample",
            "ws://name@localhost:8989/gatt",
            "ws://localhost/gatt",
            "http://localhost:8989/gatt",
            "ws://192.0.2.1:8989/gatt",
        ).forEach { assertNull(it, parseBridgeEndpoint(it)) }
    }

    @Test
    fun formatsElapsedAudioPastAnHour() {
        assertEquals("00:00", clock(-1))
        assertEquals("59:59", clock(3599))
        assertEquals("1:00:02", clock(3602))
    }
}
