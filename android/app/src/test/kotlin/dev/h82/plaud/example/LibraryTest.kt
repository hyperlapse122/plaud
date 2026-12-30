package dev.h82.plaud.example

import dev.h82.plaud.Recording
import org.junit.Assert.assertEquals
import org.junit.Test

class LibraryTest {
    private fun recording(id: Int, onDevice: Boolean, downloaded: Boolean) = Recording(
        sessionId = id.toUInt(), size = 160u, title = "Take $id", seconds = 1u, onDevice = onDevice,
        downloaded = downloaded, trashed = false, playbackPath = null, partialBytes = 0u,
    )

    @Test
    fun recordingsOnTheDeviceStayListedWhileItIsOutOfReach() {
        val previous = listOf(
            recording(1, onDevice = true, downloaded = false),
            recording(2, onDevice = true, downloaded = true),
            recording(3, onDevice = true, downloaded = true),
            recording(4, onDevice = false, downloaded = true),
        )
        // Copy 3 went away after the last list of the recorder.
        val saved = listOf(
            recording(2, onDevice = false, downloaded = true),
            recording(4, onDevice = false, downloaded = true),
        )

        assertEquals(
            listOf(
                recording(2, onDevice = true, downloaded = true),
                recording(4, onDevice = false, downloaded = true),
                recording(1, onDevice = true, downloaded = false),
            ),
            saved.withDeviceEntries(previous),
        )
    }
}
