package dev.h82.plaud.example.lynx;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.ClipData;
import android.content.DialogInterface;
import android.content.Intent;
import android.net.Uri;
import android.os.Build;
import android.view.HapticFeedbackConstants;
import androidx.annotation.Nullable;
import androidx.core.content.FileProvider;
import java.io.File;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

final class HostScreen {
  interface OnAnswer {
    void answer(@Nullable Integer action);
  }

  private static final int[] BUTTONS = {
    DialogInterface.BUTTON_POSITIVE, DialogInterface.BUTTON_NEUTRAL,
  };

  private final Activity activity;
  private AlertDialog dialog;

  HostScreen(Activity activity) {
    this.activity = activity;
  }

  void ask(String title, String message, JSONArray actions, String cancel, OnAnswer onAnswer)
      throws JSONException {
    AlertDialog asked = new AlertDialog.Builder(activity).setTitle(title).create();
    if (!message.isEmpty()) asked.setMessage(message);
    Integer[] answer = {null};
    asked.setButton(DialogInterface.BUTTON_NEGATIVE, cancel, (view, button) -> {});
    for (int i = 0; i < actions.length(); i++) {
      int action = i;
      asked.setButton(BUTTONS[i], actions.getJSONObject(i).getString("label"),
          (view, button) -> answer[0] = action);
    }
    asked.setOnDismissListener(view -> {
      if (dialog == asked) dialog = null;
      onAnswer.answer(answer[0]);
    });
    asked.show();
    for (int i = 0; i < actions.length(); i++) {
      JSONObject action = actions.getJSONObject(i);
      if (action.optBoolean("isDestructive")) {
        asked.getButton(BUTTONS[i]).setTextColor(
            activity.getResources().getColor(R.color.danger, activity.getTheme()));
      }
    }
    dialog = asked;
  }

  void share(File file) {
    Uri uri = FileProvider.getUriForFile(activity, activity.getPackageName() + ".files", file);
    Intent send = new Intent(Intent.ACTION_SEND)
        .setType("audio/ogg")
        .putExtra(Intent.EXTRA_STREAM, uri)
        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
    send.setClipData(ClipData.newRawUri(null, uri));
    activity.startActivity(Intent.createChooser(send, null));
  }

  void tick() {
    int feedback = Build.VERSION.SDK_INT >= 30
        ? HapticFeedbackConstants.CONFIRM
        : HapticFeedbackConstants.VIRTUAL_KEY;
    activity.getWindow().getDecorView().performHapticFeedback(feedback);
  }

  void leave() {
    activity.moveTaskToBack(true);
  }

  void close() {
    if (dialog != null) dialog.dismiss();
  }
}
