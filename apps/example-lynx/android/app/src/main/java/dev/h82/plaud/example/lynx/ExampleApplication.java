package dev.h82.plaud.example.lynx;

import android.app.Application;
import com.facebook.drawee.backends.pipeline.Fresco;
import com.lynx.service.http.LynxHttpService;
import com.lynx.service.image.LynxImageService;
import com.lynx.tasm.LynxEnv;
import com.lynx.tasm.service.LynxServiceCenter;
import com.lynx.xelement.XElementBehaviors;
import dev.h82.plaud.lynx.PlaudBleModule;

public final class ExampleApplication extends Application {
  @Override
  public void onCreate() {
    super.onCreate();
    Fresco.initialize(this);
    LynxServiceCenter.inst().registerService(LynxImageService.getInstance());
    LynxServiceCenter.inst().registerService(LynxHttpService.INSTANCE);
    LynxEnv.inst().init(this, null, null, new XElementBehaviors());
    LynxEnv.inst().registerModule(PlaudBleModule.NAME, PlaudBleModule.class);
    LynxEnv.inst().registerModule(HostModule.NAME, HostModule.class);
  }
}
