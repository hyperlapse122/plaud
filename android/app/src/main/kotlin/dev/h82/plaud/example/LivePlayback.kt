package dev.h82.plaud.example

import android.content.Context
import androidx.core.net.toUri
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import dev.h82.plaud.LiveAudio
import java.io.File
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.channels.BufferOverflow
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout

/** Buffers the newest pages of the stream while Android plays the current page. */
internal class LivePlayback(private val context: Context) : LiveAudio {
    private val pages = Channel<ByteArray>(capacity = 2, onBufferOverflow = BufferOverflow.DROP_OLDEST)

    override fun play(ogg: ByteArray): Boolean = pages.trySend(ogg).isSuccess

    fun finish() { pages.close() }

    fun stop() { pages.cancel() }

    suspend fun playBatches() {
        val player = recorderPlayer(context)
        try {
            for (page in pages) {
                val file = withContext(Dispatchers.IO) {
                    File.createTempFile("live-page-", ".ogg", context.cacheDir).also { it.writeBytes(page) }
                }
                try {
                    withTimeout(20_000L) { playPage(player, file) }
                } finally {
                    withContext(Dispatchers.IO + NonCancellable) { file.delete() }
                }
            }
        } finally {
            player.release()
        }
    }

    private suspend fun playPage(player: Player, file: File) {
        var listener: Player.Listener? = null
        try {
            suspendCancellableCoroutine { done ->
                val callback = object : Player.Listener {
                    override fun onPlaybackStateChanged(playbackState: Int) {
                        if (playbackState == Player.STATE_ENDED && done.isActive) done.resume(Unit)
                    }

                    override fun onPlayerError(error: PlaybackException) {
                        if (done.isActive) done.resumeWithException(error)
                    }
                }
                listener = callback
                player.addListener(callback)
                player.setMediaItem(MediaItem.fromUri(file.toUri()))
                player.prepare()
                player.play()
            }
        } finally {
            listener?.let(player::removeListener)
            player.clearMediaItems()
        }
    }
}
