package dev.h82.plaud.example.lynx;

import android.app.Activity;
import android.content.res.Configuration;
import android.os.Bundle;
import android.provider.Settings;
import android.util.Log;
import android.widget.FrameLayout;
import androidx.core.graphics.Insets;
import androidx.core.view.ViewCompat;
import androidx.core.view.WindowCompat;
import androidx.core.view.WindowInsetsCompat;
import androidx.core.view.WindowInsetsControllerCompat;
import com.lynx.react.bridge.JavaOnlyArray;
import com.lynx.tasm.LynxError;
import com.lynx.tasm.LynxView;
import com.lynx.tasm.LynxViewBuilder;
import com.lynx.tasm.LynxViewClient;
import com.lynx.tasm.TemplateData;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.util.HashMap;
import java.util.Map;

public final class MainActivity extends Activity {
  private static final String PAGE = "main.lynx.bundle";

  private FrameLayout frame;
  private LynxView page;
  private Insets bars = Insets.NONE;
  private boolean isKeyboardOpen;

  @Override
  protected void onCreate(Bundle state) {
    super.onCreate(state);
    WindowCompat.setDecorFitsSystemWindows(getWindow(), false);
    page = new LynxViewBuilder()
        .setFontScale(getResources().getConfiguration().fontScale)
        .build(this);
    page.addLynxViewClient(new LynxViewClient() {
      @Override
      public void onReceivedError(LynxError error) {
        Log.e("PlaudExample", error.getMsg());
      }
    });
    frame = new FrameLayout(this);
    frame.addView(page);
    setContentView(frame);
    ViewCompat.setOnApplyWindowInsetsListener(frame, (view, insets) -> {
      applyInsets(insets);
      return WindowInsetsCompat.CONSUMED;
    });
    applyColors();
    page.setGlobalProps(phoneSettings());
    page.renderTemplateWithBaseUrl(readPage(), TemplateData.empty(), PAGE);
  }

  @Override
  protected void onStart() {
    super.onStart();
    page.updateGlobalProps(phoneSettings());
    page.sendGlobalEvent("foreground", new JavaOnlyArray());
  }

  @Override
  public void onConfigurationChanged(Configuration configuration) {
    super.onConfigurationChanged(configuration);
    applyColors();
    page.updateFontScale(configuration.fontScale);
    page.updateGlobalProps(phoneSettings());
  }

  @Override
  @SuppressWarnings("deprecation")
  public void onBackPressed() {
    page.sendGlobalEvent("back", new JavaOnlyArray());
  }

  @Override
  protected void onDestroy() {
    page.destroy();
    super.onDestroy();
  }

  private void applyInsets(WindowInsetsCompat insets) {
    bars = insets.getInsets(
        WindowInsetsCompat.Type.systemBars() | WindowInsetsCompat.Type.displayCutout());
    Insets keyboard = insets.getInsets(WindowInsetsCompat.Type.ime());
    isKeyboardOpen = keyboard.bottom > bars.bottom;
    frame.setPadding(bars.left, 0, bars.right, isKeyboardOpen ? keyboard.bottom : 0);
    page.updateGlobalProps(phoneSettings());
  }

  private void applyColors() {
    frame.setBackgroundColor(getColorOf(R.color.background));
    WindowInsetsControllerCompat controller =
        WindowCompat.getInsetsController(getWindow(), frame);
    controller.setAppearanceLightStatusBars(!isDark());
    controller.setAppearanceLightNavigationBars(!isDark());
  }

  private int getColorOf(int id) {
    return getResources().getColor(id, getTheme());
  }

  private boolean isDark() {
    int mode = getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK;
    return mode == Configuration.UI_MODE_NIGHT_YES;
  }

  private Map<String, Object> phoneSettings() {
    float density = getResources().getDisplayMetrics().density;
    float animations =
        Settings.Global.getFloat(getContentResolver(), Settings.Global.ANIMATOR_DURATION_SCALE, 1);
    Map<String, Object> settings = new HashMap<>();
    settings.put("platform", "android");
    settings.put("language", language());
    settings.put("isDark", isDark());
    settings.put("reduceMotion", animations == 0);
    settings.put("insetTop", bars.top / density);
    settings.put("insetBottom", isKeyboardOpen ? 0 : bars.bottom / density);
    return settings;
  }

  @SuppressWarnings("deprecation")
  private String language() {
    return getResources().getConfiguration().locale.toLanguageTag();
  }

  private byte[] readPage() {
    try (InputStream input = getAssets().open(PAGE)) {
      ByteArrayOutputStream output = new ByteArrayOutputStream();
      byte[] buffer = new byte[64 * 1024];
      for (int count; (count = input.read(buffer)) != -1; ) output.write(buffer, 0, count);
      return output.toByteArray();
    } catch (IOException error) {
      throw new IllegalStateException("The page is missing. Run `pnpm build` first.", error);
    }
  }
}
