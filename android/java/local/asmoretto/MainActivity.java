// SPDX-License-Identifier: GPL-3.0-only
package local.asmoretto;

import android.app.Activity;
import android.content.Context;
import android.os.Build;
import android.os.Bundle;
import android.os.PowerManager;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.Surface;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.view.View;
import android.view.WindowManager;
import quad_native.QuadNative;

class GameView extends SurfaceView implements View.OnTouchListener, View.OnKeyListener, SurfaceHolder.Callback {
    GameView(Context c) {
        super(c);
        getHolder().addCallback(this);
        setFocusable(true); setFocusableInTouchMode(true); requestFocus();
        setOnTouchListener(this); setOnKeyListener(this);
    }
    public void surfaceCreated(SurfaceHolder h) { QuadNative.surfaceOnSurfaceCreated(h.getSurface()); }
    public void surfaceDestroyed(SurfaceHolder h) { QuadNative.surfaceOnSurfaceDestroyed(h.getSurface()); }
    public void surfaceChanged(SurfaceHolder h, int f, int w, int hh) { QuadNative.surfaceOnSurfaceChanged(h.getSurface(), w, hh); }
    // touch phases of the player library: 0 move, 1 up, 2 down, 3 cancel
    public boolean onTouch(View v, MotionEvent e) {
        int a = e.getActionMasked(), i = e.getActionIndex();
        if (a == MotionEvent.ACTION_MOVE || a == MotionEvent.ACTION_CANCEL) {
            int phase = a == MotionEvent.ACTION_MOVE ? 0 : 3;
            for (int k = 0; k < e.getPointerCount(); k++) QuadNative.surfaceOnTouch(e.getPointerId(k), phase, e.getX(k), e.getY(k));
        } else if (a == MotionEvent.ACTION_UP || a == MotionEvent.ACTION_POINTER_UP) QuadNative.surfaceOnTouch(e.getPointerId(i), 1, e.getX(i), e.getY(i));
        else if (a == MotionEvent.ACTION_DOWN || a == MotionEvent.ACTION_POINTER_DOWN) QuadNative.surfaceOnTouch(e.getPointerId(i), 2, e.getX(i), e.getY(i));
        return true;
    }
    public boolean onKey(View v, int code, KeyEvent e) {
        if (code == KeyEvent.KEYCODE_VOLUME_UP || code == KeyEvent.KEYCODE_VOLUME_DOWN || code == 0) return false;
        if (e.getAction() == KeyEvent.ACTION_DOWN) QuadNative.surfaceOnKeyDown(code);
        else if (e.getAction() == KeyEvent.ACTION_UP) QuadNative.surfaceOnKeyUp(code);
        return true;
    }
}

public class MainActivity extends Activity {
    static { System.loadLibrary("player"); }
    private GameView view;

    public void onCreate(Bundle b) {
        super.onCreate(b);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        getWindow().getAttributes().layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES;
        view = new GameView(this);
        setContentView(view);
        hideBars();
        QuadNative.activityOnCreate(this);
    }
    private void hideBars() {
        getWindow().getDecorView().setSystemUiVisibility(View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY | View.SYSTEM_UI_FLAG_FULLSCREEN
            | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_LAYOUT_STABLE | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION);
    }
    public void onWindowFocusChanged(boolean f) { super.onWindowFocusChanged(f); if (f) hideBars(); }
    protected void onResume() { super.onResume(); QuadNative.activityOnResume(); }
    protected void onPause() { super.onPause(); QuadNative.activityOnPause(); }
    protected void onDestroy() { super.onDestroy(); QuadNative.activityOnDestroy(); }
    /** The folder saves go to (read by the player). */
    public String saveDir() { return getFilesDir().getAbsolutePath(); }
    /** Asks the screen for this many pictures per second (0 = whatever the phone prefers). */
    public void setRate(final int hz) {
        runOnUiThread(new Runnable() { public void run() {
            try {
                WindowManager.LayoutParams p = getWindow().getAttributes();
                p.preferredRefreshRate = hz; getWindow().setAttributes(p);
                Surface s = view.getHolder().getSurface();
                if (Build.VERSION.SDK_INT >= 30 && s != null && s.isValid()) s.setFrameRate(hz, Surface.FRAME_RATE_COMPATIBILITY_DEFAULT);
            } catch (RuntimeException e) { }
        } });
    }
    /** How warm the phone says it is: 0 cool, 1 light, 2 moderate, 3 and more hot. */
    public int heat() {
        if (Build.VERSION.SDK_INT < 29) return 0;
        PowerManager p = (PowerManager) getSystemService(Context.POWER_SERVICE);
        return p == null ? 0 : p.getCurrentThermalStatus();
    }
    // called by the player library
    public void setFullScreen(boolean f) { runOnUiThread(new Runnable() { public void run() { hideBars(); } }); }
    public void showKeyboard(boolean s) { }
    public String getClipboardText() { return null; }
    public void setClipboardText(String s) { }
}
