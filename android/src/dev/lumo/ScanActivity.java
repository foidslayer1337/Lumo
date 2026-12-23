package dev.lumo;

import android.app.Activity;
import android.content.Intent;
import android.graphics.*;
import android.hardware.Camera;
import android.os.Bundle;
import android.view.*;
import android.widget.*;
import com.google.zxing.BinaryBitmap;
import com.google.zxing.PlanarYUVLuminanceSource;
import com.google.zxing.common.HybridBinarizer;
import com.google.zxing.qrcode.QRCodeReader;
import java.util.concurrent.*;
import java.util.concurrent.atomic.AtomicBoolean;

@SuppressWarnings("deprecation")
public final class ScanActivity extends Activity implements SurfaceHolder.Callback {
  private final ExecutorService worker = Executors.newSingleThreadExecutor();
  private final AtomicBoolean reading = new AtomicBoolean();
  private SurfaceView surface;
  private Camera camera;
  private boolean resumed, finished;
  private long last;

  @Override
  public void onCreate(Bundle b) {
    super.onCreate(b);
    getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
    FrameLayout root = new FrameLayout(this);
    root.setBackgroundColor(0xff101218);
    surface = new SurfaceView(this);
    root.addView(surface);
    surface.getHolder().addCallback(this);
    root.addView(
        new View(this) {
          @Override
          protected void onDraw(Canvas c) {
            int w = getWidth(), h = getHeight();
            float a = Math.min(w, h) * 0.37f, cx = w / 2f, cy = h / 2f;
            Paint p = new Paint(Paint.ANTI_ALIAS_FLAG);
            p.setColor(0x99101218);
            c.drawRect(0, 0, w, cy - a, p);
            c.drawRect(0, cy + a, w, h, p);
            c.drawRect(0, cy - a, cx - a, cy + a, p);
            c.drawRect(cx + a, cy - a, w, cy + a, p);
            p.setStyle(Paint.Style.STROKE);
            p.setStrokeWidth(5);
            p.setColor(0xff88f3c6);
            c.drawRoundRect(cx - a, cy - a, cx + a, cy + a, 28, 28, p);
          }
        });
    TextView text = new TextView(this);
    text.setText("Zeskanuj kod z komputera");
    text.setTextSize(20);
    text.setTextColor(Color.WHITE);
    text.setGravity(Gravity.CENTER);
    root.addView(
        text,
        new FrameLayout.LayoutParams(
            -1, (int) (getResources().getDisplayMetrics().heightPixels * 0.32), Gravity.TOP));
    Button back = new Button(this);
    back.setText("Wróć");
    back.setAllCaps(false);
    back.setOnClickListener(v -> finish());
    FrameLayout.LayoutParams l =
        new FrameLayout.LayoutParams(-2, -2, Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL);
    l.bottomMargin = (int) (getResources().getDisplayMetrics().density * 52);
    root.addView(back, l);
    setContentView(root);
  }

  private void start() {
    if (!resumed || finished || camera != null || !surface.getHolder().getSurface().isValid())
      return;
    try {
      Camera c = Camera.open();
      camera = c;
      Camera.Parameters params = c.getParameters();
      Camera.Size best = params.getPreviewSize();
      double score = Double.MAX_VALUE;
      for (Camera.Size s : params.getSupportedPreviewSizes()) {
        double test = Math.abs(s.width - 1280) + Math.abs(s.height - 720);
        if (test < score) {
          score = test;
          best = s;
        }
      }
      params.setPreviewSize(best.width, best.height);
      params.setPreviewFormat(ImageFormat.NV21);
      if (params.getSupportedFocusModes().contains(Camera.Parameters.FOCUS_MODE_CONTINUOUS_PICTURE))
        params.setFocusMode(Camera.Parameters.FOCUS_MODE_CONTINUOUS_PICTURE);
      c.setParameters(params);
      c.setDisplayOrientation(90);
      int w = best.width, h = best.height;
      int screenW = getResources().getDisplayMetrics().widthPixels;
      int screenH = getResources().getDisplayMetrics().heightPixels;
      float scale = Math.max((float) screenW / h, (float) screenH / w);
      surface.setLayoutParams(
          new FrameLayout.LayoutParams(
              Math.round(h * scale), Math.round(w * scale), Gravity.CENTER));
      c.setPreviewDisplay(surface.getHolder());
      c.setPreviewCallback(
          (data, source) -> {
            long now = android.os.SystemClock.elapsedRealtime();
            if (data == null || finished || now - last < 170 || !reading.compareAndSet(false, true))
              return;
            last = now;
            worker.execute(
                () -> {
                  try {
                    PlanarYUVLuminanceSource lum =
                        new PlanarYUVLuminanceSource(data, w, h, 0, 0, w, h, false);
                    String code =
                        new QRCodeReader()
                            .decode(new BinaryBitmap(new HybridBinarizer(lum)))
                            .getText();
                    Link.parse(code);
                    runOnUiThread(
                        () -> {
                          if (!resumed || finished) return;
                          finished = true;
                          setResult(RESULT_OK, new Intent().putExtra("code", code));
                          finish();
                        });
                  } catch (Exception ignored) {
                  } finally {
                    reading.set(false);
                  }
                });
          });
      c.startPreview();
    } catch (Exception e) {
      Toast.makeText(this, "Nie można otworzyć aparatu. Użyj wklejania kodu.", Toast.LENGTH_LONG)
          .show();
      finish();
    }
  }

  private void stop() {
    if (camera != null) {
      camera.setPreviewCallback(null);
      camera.stopPreview();
      camera.release();
      camera = null;
    }
  }

  @Override
  public void surfaceCreated(SurfaceHolder holder) {
    start();
  }

  @Override
  public void surfaceChanged(SurfaceHolder holder, int f, int w, int h) {}

  @Override
  public void surfaceDestroyed(SurfaceHolder holder) {
    stop();
  }

  @Override
  protected void onResume() {
    super.onResume();
    resumed = true;
    start();
  }

  @Override
  protected void onPause() {
    resumed = false;
    stop();
    super.onPause();
  }

  @Override
  protected void onDestroy() {
    worker.shutdownNow();
    super.onDestroy();
  }
}
