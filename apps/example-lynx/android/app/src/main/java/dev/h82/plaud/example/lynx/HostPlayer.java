package dev.h82.plaud.example.lynx;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.media.AudioAttributes;
import android.media.AudioManager;
import android.media.MediaPlayer;
import android.os.Build;
import java.io.File;
import java.io.IOException;
import org.json.JSONException;
import org.json.JSONObject;

@SuppressWarnings("deprecation")
final class HostPlayer {
  private final Context context;
  private final AudioManager audio;
  private final AudioManager.OnAudioFocusChangeListener onFocusChange = change -> {
    if (change != AudioManager.AUDIOFOCUS_GAIN) pause();
  };
  private final BroadcastReceiver onNoisy = new BroadcastReceiver() {
    @Override
    public void onReceive(Context receiverContext, Intent intent) {
      pause();
    }
  };
  private MediaPlayer player;
  private float speed = 1;

  HostPlayer(Context context) {
    this.context = context.getApplicationContext();
    audio = (AudioManager) context.getSystemService(Context.AUDIO_SERVICE);
  }

  void open(File file) throws IOException {
    close();
    MediaPlayer opened = new MediaPlayer();
    try {
      opened.setAudioAttributes(new AudioAttributes.Builder()
          .setUsage(AudioAttributes.USAGE_MEDIA)
          .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH)
          .build());
      opened.setDataSource(file.getPath());
      opened.prepare();
    } catch (IOException | RuntimeException error) {
      opened.release();
      throw error;
    }
    speed = 1;
    player = opened;
    context.registerReceiver(onNoisy, new IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY));
  }

  void start() {
    int focus = audio.requestAudioFocus(
        onFocusChange, AudioManager.STREAM_MUSIC, AudioManager.AUDIOFOCUS_GAIN);
    if (focus != AudioManager.AUDIOFOCUS_REQUEST_GRANTED) return;
    opened().start();
    applySpeed();
  }

  void pause() {
    if (player != null && player.isPlaying()) player.pause();
  }

  void seek(double seconds) {
    long milliseconds = Math.round(seconds * 1000);
    if (Build.VERSION.SDK_INT >= 26) opened().seekTo(milliseconds, MediaPlayer.SEEK_CLOSEST);
    else opened().seekTo((int) milliseconds);
  }

  void setSpeed(float value) {
    speed = value;
    // A new speed would start a paused player.
    if (opened().isPlaying()) applySpeed();
  }

  JSONObject status() throws JSONException {
    return new JSONObject()
        .put("position", opened().getCurrentPosition() / 1000.0)
        .put("isPlaying", opened().isPlaying());
  }

  void close() {
    if (player == null) return;
    player.release();
    player = null;
    audio.abandonAudioFocus(onFocusChange);
    context.unregisterReceiver(onNoisy);
  }

  private void applySpeed() {
    player.setPlaybackParams(player.getPlaybackParams().setSpeed(speed));
  }

  private MediaPlayer opened() {
    if (player == null) throw new IllegalStateException("No file is open");
    return player;
  }
}
