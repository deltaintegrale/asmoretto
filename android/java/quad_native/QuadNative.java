// SPDX-License-Identifier: GPL-3.0-only
package quad_native;

import android.view.Surface;

/** Native functions of the player library. JNI requires exactly these names in this class. */
public final class QuadNative {
    private QuadNative() { }

    // activity lifecycle
    public static native void activityOnCreate(Object activity);
    public static native void activityOnResume();
    public static native void activityOnPause();
    public static native void activityOnDestroy();

    // drawing surface
    public static native void surfaceOnSurfaceCreated(Surface s);
    public static native void surfaceOnSurfaceChanged(Surface s, int w, int h);
    public static native void surfaceOnSurfaceDestroyed(Surface s);

    // touch and key input
    public static native void surfaceOnTouch(int finger, int phase, float x, float y);
    public static native void surfaceOnKeyDown(int key);
    public static native void surfaceOnKeyUp(int key);
}
