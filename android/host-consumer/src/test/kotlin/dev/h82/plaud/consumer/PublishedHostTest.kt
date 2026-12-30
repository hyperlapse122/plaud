package dev.h82.plaud.consumer

import dev.h82.plaud.host.Emulator
import org.junit.Assert.assertTrue
import org.junit.Test

class PublishedHostTest {
    @Test
    fun resolvesAndLoadsThePublishedHostArtifact() {
        Emulator("""{"recordingSeconds":[3]}""").use { emulator ->
            try {
                assertTrue(emulator.url().startsWith("ws://127.0.0.1:"))
                assertTrue(emulator.token().isNotBlank())
                assertTrue(emulator.status().contains("recordings"))
            } finally {
                emulator.shutdown()
            }
        }
    }
}
