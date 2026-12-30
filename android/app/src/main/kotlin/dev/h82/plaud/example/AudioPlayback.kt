package dev.h82.plaud.example

import android.app.PendingIntent
import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.Player
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.session.MediaController
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSessionService
import androidx.media3.session.SessionToken
import android.content.ComponentName
import androidx.core.net.toUri
import com.google.common.util.concurrent.Futures
import java.io.File
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext

internal fun recorderPlayer(context: Context): ExoPlayer {
    val attributes = AudioAttributes.Builder()
        .setUsage(C.USAGE_MEDIA)
        .setContentType(C.AUDIO_CONTENT_TYPE_SPEECH)
        .build()
    return ExoPlayer.Builder(context).build().apply {
        setAudioAttributes(attributes, true)
        setHandleAudioBecomingNoisy(true)
    }
}

class AudioPlaybackService : MediaSessionService() {
    private var mediaSession: MediaSession? = null

    override fun onCreate() {
        super.onCreate()
        val player = recorderPlayer(this)
        val launch = PendingIntent.getActivity(
            this, 0, Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        mediaSession = MediaSession.Builder(this, player)
            .setSessionActivity(launch)
            .setCallback(object : MediaSession.Callback {
                override fun onAddMediaItems(
                    mediaSession: MediaSession,
                    controller: MediaSession.ControllerInfo,
                    mediaItems: List<MediaItem>,
                ): com.google.common.util.concurrent.ListenableFuture<List<MediaItem>> {
                    val resolved = mediaItems.mapNotNull { media ->
                        val uri = media.requestMetadata.mediaUri ?: return@mapNotNull null
                        val path = uri.path ?: return@mapNotNull null
                        if (uri.scheme != "file" || !isPrivateAudio(File(path))) return@mapNotNull null
                        media.buildUpon().setUri(uri).build()
                    }
                    return Futures.immediateFuture(resolved)
                }
            })
            .build()
    }

    private fun isPrivateAudio(file: File): Boolean = runCatching {
        val path = file.canonicalFile.toPath()
        file.isFile && listOf(filesDir, noBackupFilesDir, cacheDir).any { path.startsWith(it.canonicalFile.toPath()) }
    }.getOrDefault(false)

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaSession? = mediaSession

    override fun onDestroy() {
        mediaSession?.let {
            it.player.release()
            it.release()
        }
        mediaSession = null
        super.onDestroy()
    }
}

private data class PlaybackSnapshot(
    val current: String? = null,
    val positionMs: Long = 0,
    val durationMs: Long = 0,
    val playing: Boolean = false,
    val rate: Float = 1f,
    val failed: Boolean = false,
)

internal class AudioControl {
    var controller by mutableStateOf<MediaController?>(null)
    private var display by mutableStateOf(PlaybackSnapshot())
    private var unavailable by mutableStateOf(false)
    val ready get() = controller != null

    fun track(player: Player) {
        display = PlaybackSnapshot(
            player.currentMediaItem?.mediaId, player.currentPosition, player.duration.coerceAtLeast(0),
            player.isPlaying, player.playbackParameters.speed, player.playerError != null,
        )
    }

    fun serviceUnavailable() { unavailable = true }

    fun playing(file: File): Boolean = display.current == file.absolutePath && display.playing
    fun position(file: File): Long = if (display.current == file.absolutePath) display.positionMs else 0
    fun duration(file: File): Long = if (display.current == file.absolutePath) display.durationMs else 0
    fun rate(file: File): Float = if (display.current == file.absolutePath) display.rate else 1f

    fun problemFor(file: File?): Int? =
        if (file != null && (unavailable || display.current == file.absolutePath && display.failed)) R.string.play_failed else null

    fun play(file: File, title: String) {
        val player = controller ?: return
        if (player.currentMediaItem?.mediaId != file.absolutePath) {
            prepare(player, file, title)
        } else if (player.playbackState == Player.STATE_ENDED) {
            player.seekTo(0)
        } else if (player.playerError != null) {
            player.prepare()
        }
        player.play()
    }

    fun pause() { controller?.pause() }

    fun stop(file: File?) {
        val player = controller ?: return
        if (player.currentMediaItem?.mediaId == file?.absolutePath) player.clearMediaItems()
    }

    fun seek(file: File, title: String, ms: Long) {
        val player = controller ?: return
        if (player.currentMediaItem?.mediaId != file.absolutePath) prepare(player, file, title)
        player.seekTo(ms.coerceAtLeast(0))
    }

    fun nextRate(file: File, title: String) {
        val player = controller ?: return
        if (player.currentMediaItem?.mediaId != file.absolutePath) prepare(player, file, title)
        val choices = listOf(1f, 1.25f, 1.5f, 2f)
        val current = choices.indexOf(player.playbackParameters.speed)
        player.setPlaybackSpeed(choices[(current + 1) % choices.size])
    }

    private fun prepare(player: MediaController, file: File, title: String) {
        val uri: Uri = file.toUri()
        player.setMediaItem(
            MediaItem.Builder()
                .setMediaId(file.absolutePath)
                .setUri(uri)
                .setRequestMetadata(MediaItem.RequestMetadata.Builder().setMediaUri(uri).build())
                .setMediaMetadata(MediaMetadata.Builder().setTitle(title).build())
                .build(),
        )
        player.setPlaybackSpeed(1f)
        player.prepare()
    }
}

@Composable
internal fun rememberAudioControl(): AudioControl {
    val context = LocalContext.current.applicationContext
    val control = remember { AudioControl() }
    DisposableEffect(context, control) {
        val token = SessionToken(context, ComponentName(context, AudioPlaybackService::class.java))
        val future = MediaController.Builder(context, token).buildAsync()
        val listener = object : Player.Listener {
            override fun onEvents(player: Player, events: Player.Events) = control.track(player)
        }
        future.addListener({
            runCatching { future.get() }.onSuccess { player ->
                control.controller = player
                player.addListener(listener)
                control.track(player)
            }.onFailure { if (!future.isCancelled) control.serviceUnavailable() }
        }, ContextCompat.getMainExecutor(context))
        onDispose {
            control.controller?.removeListener(listener)
            MediaController.releaseFuture(future)
            control.controller = null
        }
    }
    val player = control.controller
    LaunchedEffect(player) {
        if (player != null) {
            while (true) {
                control.track(player)
                delay(250L)
            }
        }
    }
    return control
}

@Composable
internal fun RecordingPlayer(file: File, title: String, seconds: UInt, audio: AudioControl) {
    val length = if (seconds > 0u) seconds.toLong() * 1000 else audio.duration(file)
    val position = audio.position(file).coerceIn(0, length)
    var dragging by remember(file) { mutableStateOf<Float?>(null) }
    val sliderLabel = stringResource(R.string.title_position)
    val rate = audio.rate(file).toString().removeSuffix(".0")
    val playing = audio.playing(file)
    Surface(
        modifier = Modifier.fillMaxWidth(),
        shape = MaterialTheme.shapes.large,
        color = MaterialTheme.colorScheme.surfaceContainer,
    ) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Slider(
                value = dragging ?: position.toFloat(),
                onValueChange = { dragging = it },
                onValueChangeFinished = {
                    dragging?.let { audio.seek(file, title, it.toLong()) }
                    dragging = null
                },
                valueRange = 0f..length.coerceAtLeast(1).toFloat(),
                enabled = length > 0 && audio.ready,
                modifier = Modifier.semantics { contentDescription = sliderLabel },
            )
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                Note(clock((dragging?.toLong() ?: position) / 1000))
                Note(clock(length / 1000))
            }
            Row(
                Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.Center,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                TextButton(
                    onClick = { audio.seek(file, title, (position - 15_000).coerceAtLeast(0)) },
                    enabled = audio.ready,
                    modifier = Modifier.weight(1f),
                ) { Text(stringResource(R.string.back_15), textAlign = TextAlign.Center) }
                IconButton(
                    enabled = audio.ready,
                    onClick = { if (playing) audio.pause() else audio.play(file, title) },
                ) {
                    Graphic(
                        if (playing) R.drawable.ic_pause else R.drawable.ic_play,
                        stringResource(if (playing) R.string.playback_pause else R.string.play),
                    )
                }
                TextButton(
                    onClick = { audio.seek(file, title, (position + 15_000).coerceAtMost(length)) },
                    enabled = audio.ready,
                    modifier = Modifier.weight(1f),
                ) { Text(stringResource(R.string.forward_15), textAlign = TextAlign.Center) }
            }
            val speed = stringResource(R.string.speed)
            val rateLabel = stringResource(R.string.playback_rate, rate)
            TextButton(
                onClick = { audio.nextRate(file, title) },
                enabled = audio.ready,
                modifier = Modifier.align(Alignment.CenterHorizontally).semantics { contentDescription = "$speed $rateLabel" },
            ) { Text(rateLabel) }
        }
    }
}

internal suspend fun shareRecording(context: Context, file: File, title: String) {
    val intent = withContext(Dispatchers.IO) {
        val folder = File(context.cacheDir, "shared_audio").apply { mkdirs() }
        val fresh = System.currentTimeMillis() - TimeUnit.DAYS.toMillis(1)
        folder.listFiles()?.filter { it.lastModified() < fresh }?.forEach { it.delete() }
        val displayName = title.filterNot { it in "/\\:" || it.isISOControl() }.trim().take(52).ifBlank { "recording" }
        val export = File.createTempFile("plaud-$displayName-", ".ogg", folder)
        file.copyTo(export, overwrite = true)
        val uri = FileProvider.getUriForFile(context, "${context.packageName}.files", export, "$displayName.ogg")
        Intent(Intent.ACTION_SEND).apply {
            type = "audio/ogg"
            putExtra(Intent.EXTRA_STREAM, uri)
            clipData = ClipData.newUri(context.contentResolver, displayName, uri)
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }
    }
    context.startActivity(Intent.createChooser(intent, context.getString(R.string.share)))
}
