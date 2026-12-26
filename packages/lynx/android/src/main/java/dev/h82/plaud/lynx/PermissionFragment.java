package dev.h82.plaud.lynx;

import android.app.Activity;
import android.app.Fragment;

/** Receives the answer to a permission question without help from the activity of the host app. */
@SuppressWarnings("deprecation")
public final class PermissionFragment extends Fragment {
  private static final int REQUEST_CODE = 1;
  private Runnable onAnswer;

  static void request(Activity activity, String[] permissions, Runnable onAnswer) {
    PermissionFragment fragment = new PermissionFragment();
    fragment.onAnswer = onAnswer;
    activity.getFragmentManager().beginTransaction().add(fragment, null).commitAllowingStateLoss();
    activity.getFragmentManager().executePendingTransactions();
    fragment.requestPermissions(permissions, REQUEST_CODE);
  }

  @Override
  public void onRequestPermissionsResult(int requestCode, String[] permissions, int[] results) {
    getFragmentManager().beginTransaction().remove(this).commitAllowingStateLoss();
    if (onAnswer != null) onAnswer.run();
  }
}
