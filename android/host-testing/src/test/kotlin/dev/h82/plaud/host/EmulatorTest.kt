package dev.h82.plaud.host

import java.net.URI
import java.net.http.HttpClient
import java.net.http.HttpRequest
import java.net.http.HttpResponse
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class EmulatorTest {
    @Test
    fun hostRunsIndependentAuthenticatedBridges() {
        val first = Emulator("""{"recordingSeconds":[3]}""")
        try {
            val second = Emulator("""{"recordingSeconds":[8]}""")
            try {
                assertNotEquals(first.url(), second.url())
                assertNotEquals(first.token(), second.token())
                val reply = first.command("add_recording", """{"seconds":2,"startedAt":1700000000}""")
                assertTrue(reply.contains("1700000000"))
                assertTrue(first.events(0uL).contains("add_recording"))
                assertTrue(!second.events(0uL).contains("add_recording"))
                val statusEndpoint = URI(first.url()).let { URI("http", null, it.host, it.port, "/api/status", null, null) }
                val http = HttpClient.newBuilder().version(HttpClient.Version.HTTP_1_1).build()
                fun status(token: String): HttpResponse<String> = http.send(
                    HttpRequest.newBuilder(statusEndpoint).header("Authorization", "Bearer $token").build(),
                    HttpResponse.BodyHandlers.ofString(),
                )
                val valid = status(first.token())
                assertEquals(200, valid.statusCode())
                assertTrue(valid.body().contains("recordings"))
                assertEquals(401, status(second.token()).statusCode())
            } finally {
                second.shutdown()
                second.destroy()
            }
        } finally {
            first.shutdown()
            first.destroy()
        }
    }
}
