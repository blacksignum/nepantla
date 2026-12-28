// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import android.Manifest;
import android.app.Application;
import android.content.Context;
import android.content.pm.PackageManager;
import android.graphics.ImageFormat;
import android.graphics.Rect;
import android.hardware.DataSpace;
import android.hardware.camera2.CameraAccessException;
import android.hardware.camera2.CameraCaptureSession;
import android.hardware.camera2.CameraCharacteristics;
import android.hardware.camera2.CameraDevice;
import android.hardware.camera2.CameraManager;
import android.hardware.camera2.CaptureRequest;
import android.hardware.camera2.params.OutputConfiguration;
import android.hardware.camera2.params.SessionConfiguration;
import android.hardware.camera2.params.StreamConfigurationMap;
import android.hardware.display.DisplayManager;
import android.media.Image;
import android.media.ImageReader;
import android.os.Build;
import android.os.Handler;
import android.os.HandlerThread;
import android.os.Process;
import android.os.SystemClock;
import android.util.Log;
import android.util.Range;
import android.util.Size;
import android.view.Display;
import android.view.Surface;
import java.nio.ByteBuffer;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.Comparator;
import java.util.List;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.Executor;
import java.util.concurrent.TimeUnit;

final class MediaCamera extends Media.Session implements ImageReader.OnImageAvailableListener {
    private static final int[][] SIZES = {{320, 240}, {640, 480}, {1280, 720}, {1920, 1080}};
    private static final int MAX_FPS = 30, MAX_SIDE = 4096, IMAGES = 3;
    private static final int RANGES = 7 << 27; // Range field in Android DataSpace values
    // Report failures within OPEN_MS to the original caller, before the worker's 10-second timeout.
    private static final int OPEN_MS = 6000, END_MS = 2000, LINGER_MS = 10000;
    // Serialize openCamera() calls. The camera service rejects a second call if the first takes more than 3 seconds.
    private static final Object OPENING = new Object();

    private final String id;
    private final DisplayManager displays;
    private final int facing, sensor;
    private final boolean wholeClock;
    private final long period; // Target frame interval in ns, or 0 if the camera already limits the frame rate
    private int width, height; // Requested frame dimensions in the original display orientation
    private boolean tall;
    private final CountDownLatch done = new CountDownLatch(1); // opened or failed
    private final HandlerThread thread = new HandlerThread("NepantlaCamera");
    private Handler handler;
    private ImageReader reader;
    private CameraDevice device;
    private boolean over, failed;
    private long next;
    private final ByteBuffer[] planes = new ByteBuffer[3];
    private final int[] strides = new int[6], crop = new int[4];

    private MediaCamera(Application app, String id, CameraCharacteristics c, Range<Integer> range, int fps) {
        super("NepantlaCameraLink");
        this.id = id;
        displays = (DisplayManager) app.getSystemService(Context.DISPLAY_SERVICE);
        facing = value(c, CameraCharacteristics.LENS_FACING, CameraCharacteristics.LENS_FACING_BACK);
        sensor = value(c, CameraCharacteristics.SENSOR_ORIENTATION, 0);
        // Some cameras use a clock that includes time spent suspended.
        wholeClock = value(c, CameraCharacteristics.SENSOR_INFO_TIMESTAMP_SOURCE,
                CameraCharacteristics.SENSOR_INFO_TIMESTAMP_SOURCE_UNKNOWN)
                == CameraCharacteristics.SENSOR_INFO_TIMESTAMP_SOURCE_REALTIME;
        period = range != null && range.getUpper() <= fps ? 0 : 1000000000L / fps;
    }

    private static int value(CameraCharacteristics c, CameraCharacteristics.Key<Integer> key, int otherwise) {
        Integer v = c.get(key);
        return v == null ? otherwise : v;
    }

    // Clockwise rotation in degrees to match the display. Like Chromium, treat all cameras except rear-facing
    // ones as front-facing when computing the rotation.
    private static int rotation(DisplayManager displays, int facing, int sensor) {
        Display d = displays.getDisplay(Display.DEFAULT_DISPLAY);
        int turned = d == null ? Surface.ROTATION_0 : d.getRotation();
        int degrees = turned * 90;
        return (sensor + (facing == CameraCharacteristics.LENS_FACING_BACK ? 360 - degrees : degrees)) % 360;
    }

    private static Size[] sizes(CameraCharacteristics c) {
        StreamConfigurationMap map = c.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP);
        Size[] found = map == null ? null : map.getOutputSizes(ImageFormat.YUV_420_888);
        if (found == null) return new Size[0];
        found = found.clone();
        Arrays.sort(found, new Comparator<Size>() {
            @Override
            public int compare(Size a, Size b) {
                return Long.compare(area(a), area(b));
            }
        });
        return found;
    }

    private static long area(Size s) {
        return (long) s.getWidth() * s.getHeight();
    }

    // Each camera reports its ID, facing direction and supported WxH@FPS combinations in the current orientation,
    // smallest first.
    static void list(Application app, StringBuilder out) {
        CameraManager manager = (CameraManager) app.getSystemService(Context.CAMERA_SERVICE);
        DisplayManager displays = (DisplayManager) app.getSystemService(Context.DISPLAY_SERVICE);
        try {
            for (String id : manager.getCameraIdList()) {
                if (id.indexOf('\t') >= 0 || id.indexOf('\n') >= 0 || id.indexOf(' ') >= 0) continue;
                list(manager, displays, id, out);
            }
        } catch (CameraAccessException | RuntimeException e) {
            Log.w(Factory.TAG, "cameras not listed: " + e);
        }
    }

    private static void list(CameraManager manager, DisplayManager displays, String id, StringBuilder out) {
        try {
            CameraCharacteristics c = manager.getCameraCharacteristics(id);
            int facing = value(c, CameraCharacteristics.LENS_FACING, CameraCharacteristics.LENS_FACING_BACK);
            boolean tall = rotation(displays, facing, value(c, CameraCharacteristics.SENSOR_ORIENTATION, 0)) % 180 != 0;
            List<Size> usual = new ArrayList<>(), all = new ArrayList<>();
            for (Size s : sizes(c)) {
                if (s.getWidth() > SIZES[SIZES.length - 1][0] || s.getHeight() > SIZES[SIZES.length - 1][1]) continue;
                if (((s.getWidth() | s.getHeight()) & 1) != 0) continue;
                all.add(s);
                for (int[] u : SIZES) if (s.getWidth() == u[0] && s.getHeight() == u[1]) usual.add(s);
            }
            if (usual.isEmpty()) usual = all;
            if (usual.isEmpty()) return;
            out.append("camera\t").append(id).append('\t')
                    .append(facing == CameraCharacteristics.LENS_FACING_FRONT ? "front"
                            : facing == CameraCharacteristics.LENS_FACING_EXTERNAL ? "external" : "back")
                    .append('\t');
            int most = fastest(c);
            for (int i = 0; i < usual.size(); i++) {
                Size s = usual.get(i);
                if (i > 0) out.append(',');
                out.append(tall ? s.getHeight() : s.getWidth()).append('x').append(tall ? s.getWidth() : s.getHeight())
                        .append('@').append(most);
            }
            out.append('\n');
        } catch (CameraAccessException | RuntimeException e) {
            Log.w(Factory.TAG, "camera " + id + " not listed: " + e);
        }
    }

    private static int fastest(CameraCharacteristics c) {
        Range<Integer>[] ranges = c.get(CameraCharacteristics.CONTROL_AE_AVAILABLE_TARGET_FPS_RANGES);
        int most = 0;
        if (ranges != null) for (Range<Integer> r : ranges) most = Math.max(most, r.getUpper());
        return most <= 0 ? MAX_FPS : Math.min(most, MAX_FPS);
    }

    // Choose the lowest upper bound that reaches the requested frame rate, or the highest available if none does.
    // Break ties by choosing the narrowest range.
    private static Range<Integer> range(CameraCharacteristics c, int fps) {
        Range<Integer>[] ranges = c.get(CameraCharacteristics.CONTROL_AE_AVAILABLE_TARGET_FPS_RANGES);
        Range<Integer> best = null;
        if (ranges == null) return null;
        for (Range<Integer> r : ranges) {
            if (best == null) {
                best = r;
                continue;
            }
            int a = r.getUpper(), b = best.getUpper();
            boolean nearer = a >= fps ? b < fps || a < b : b < fps && a > b;
            if (nearer || a == b && r.getLower() > best.getLower()) best = r;
        }
        return best;
    }

    // Sizes are sorted by area. Prefer the smallest size that covers the request and matches its aspect ratio,
    // then the smallest that covers it, then the largest allowed size.
    private static Size pick(Size[] sizes, int width, int height) {
        Size covers = null, largest = null;
        for (Size s : sizes) {
            if (s.getWidth() > MAX_SIDE || s.getHeight() > MAX_SIDE) continue;
            largest = s;
            if (s.getWidth() < width || s.getHeight() < height) continue;
            if ((long) s.getWidth() * height == (long) s.getHeight() * width) return s;
            if (covers == null) covers = s;
        }
        return covers != null ? covers : largest;
    }

    static int open(Application app, String id, int width, int height, int fps) {
        if (app.checkSelfPermission(Manifest.permission.CAMERA) != PackageManager.PERMISSION_GRANTED)
            return -Media.NO_PERMISSION;
        if (width < 16 || height < 16 || width > MAX_SIDE || height > MAX_SIDE || ((width | height) & 1) != 0)
            return -Media.FAILED;
        CameraManager manager = (CameraManager) app.getSystemService(Context.CAMERA_SERVICE);
        try {
            if (!Arrays.asList(manager.getCameraIdList()).contains(id)) return -Media.NAME;
            CameraCharacteristics c = manager.getCameraCharacteristics(id);
            replace(id);
            int rate = Math.max(1, Math.min(fps, 120));
            Range<Integer> range = range(c, rate);
            MediaCamera camera = new MediaCamera(app, id, c, range, rate);
            boolean tall = rotation(camera.displays, camera.facing, camera.sensor) % 180 != 0;
            camera.width = width;
            camera.height = height;
            camera.tall = tall;
            Size size = pick(sizes(c), tall ? height : width, tall ? width : height);
            if (size == null || !camera.connect()) return -Media.FAILED;
            boolean opened = false;
            try {
                opened = camera.start(manager, size, range);
            } finally {
                if (!opened) camera.abandon();
            }
            return opened ? camera.go() : -Media.FAILED;
        } catch (CameraAccessException e) {
            Log.w(Factory.TAG, "camera " + id + ": " + e);
            return -Media.FAILED;
        }
    }

    // Release the previous session before reopening the same camera, for example when a page changes its
    // constraints.
    private static void replace(String id) {
        for (Media.Session s : Media.live()) {
            if (!(s instanceof MediaCamera) || !((MediaCamera) s).id.equals(id)) continue;
            s.end();
            try {
                s.join(END_MS);
            } catch (InterruptedException e) {
                Thread.currentThread().interrupt();
            }
        }
    }

    // Return false if the camera fails to open before the timeout. A true result can mean the camera is still
    // opening. A later failure closes the session.
    private boolean start(final CameraManager manager, Size size, final Range<Integer> range) {
        thread.start();
        handler = new Handler(thread.getLooper());
        reader = ImageReader.newInstance(size.getWidth(), size.getHeight(), ImageFormat.YUV_420_888, IMAGES);
        reader.setOnImageAvailableListener(this, handler);
        final Executor here = new Executor() {
            @Override
            public void execute(Runnable r) {
                handler.post(r);
            }
        };
        final CameraCaptureSession.StateCallback session = new CameraCaptureSession.StateCallback() {
            @Override
            public void onConfigured(CameraCaptureSession s) {
                try {
                    synchronized (lock) {
                        if (over) return;
                        if (!Media.ring(link(), width, height)) throw new IllegalStateException("no ring");
                        CaptureRequest.Builder b = device.createCaptureRequest(CameraDevice.TEMPLATE_RECORD);
                        b.addTarget(reader.getSurface());
                        if (range != null) b.set(CaptureRequest.CONTROL_AE_TARGET_FPS_RANGE, range);
                        s.setRepeatingRequest(b.build(), null, handler);
                    }
                    done.countDown();
                } catch (CameraAccessException | RuntimeException e) {
                    fail(e.toString());
                }
            }

            @Override
            public void onConfigureFailed(CameraCaptureSession s) {
                fail("not configured");
            }
        };
        final CameraDevice.StateCallback camera = new CameraDevice.StateCallback() {
            @Override
            public void onOpened(CameraDevice d) {
                try {
                    synchronized (lock) {
                        if (over) {
                            d.close();
                            return;
                        }
                        device = d;
                        OutputConfiguration frames = new OutputConfiguration(reader.getSurface());
                        d.createCaptureSession(new SessionConfiguration(SessionConfiguration.SESSION_REGULAR,
                                Collections.singletonList(frames), here, session));
                    }
                } catch (CameraAccessException | RuntimeException e) {
                    fail(e.toString());
                }
            }

            // Another app took the camera or a policy change revoked access.
            @Override
            public void onDisconnected(CameraDevice d) {
                d.close();
                fail("disconnected");
            }

            @Override
            public void onError(CameraDevice d, int error) {
                d.close();
                fail("error " + error);
            }
        };
        handler.post(new Runnable() {
            @Override
            public void run() {
                Media.priority(Process.THREAD_PRIORITY_VIDEO);
                try {
                    synchronized (OPENING) {
                        synchronized (lock) {
                            if (over) return;
                        }
                        manager.openCamera(id, camera, handler);
                    }
                } catch (CameraAccessException | RuntimeException e) {
                    fail(e.toString());
                }
            }
        });
        try {
            done.await(OPEN_MS, TimeUnit.MILLISECONDS);
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            return false;
        }
        synchronized (lock) {
            return !failed;
        }
    }

    private void fail(String why) {
        Log.w(Factory.TAG, "camera " + id + ": " + why);
        synchronized (lock) {
            failed = true;
        }
        end();
        done.countDown();
    }

    // Maintain the requested average frame rate. Reset the schedule after a gap or a backward clock jump.
    private boolean due(long now) {
        long early = next - now;
        if (early > period / 4 && early < 2 * period) return false;
        next = (Math.abs(early) < 2 * period ? next : now) + period;
        return true;
    }

    // Camera2 defaults to full-range JFIF for this format. Android 13 and later can report a different data space.
    private static boolean full(Image image) {
        return Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU
                || (image.getDataSpace() & RANGES) != DataSpace.RANGE_LIMITED;
    }

    @Override
    public void onImageAvailable(ImageReader r) {
        try (Image image = r.acquireLatestImage()) {
            if (image == null) return;
            long now = image.getTimestamp();
            if (!due(now)) return;
            Image.Plane[] p = image.getPlanes();
            for (int i = 0; i < 3; i++) {
                planes[i] = p[i].getBuffer();
                strides[2 * i] = p[i].getRowStride();
                strides[2 * i + 1] = p[i].getPixelStride();
            }
            Rect box = image.getCropRect();
            crop[0] = box.left;
            crop[1] = box.top;
            crop[2] = box.width();
            crop[3] = box.height();
            long taken = wholeClock ? now - (SystemClock.elapsedRealtimeNanos() - System.nanoTime()) : now;
            if (Math.abs(System.nanoTime() - taken) > 1000000000L) taken = System.nanoTime();
            int turn = rotation(displays, facing, sensor), sent = 0;
            boolean turned = turn % 180 != 0 != tall;
            synchronized (lock) {
                long link = link();
                if (link != 0 && !over)
                    sent = Media.frame(link, planes, strides, crop, turn, full(image), turned ? height : width,
                            turned ? width : height, taken);
            }
            if (sent < 0) end();
        } catch (RuntimeException e) {
            fail(e.toString()); // An uncaught exception here would terminate the app.
        }
    }

    @Override
    void serve() {
        long link = link();
        while (Media.released(link)) {}
    }

    @Override
    void release() {
        CameraDevice d;
        synchronized (lock) {
            over = true;
            d = device;
            device = null;
        }
        if (d != null) d.close();
        if (handler == null) return;
        handler.post(new Runnable() {
            @Override
            public void run() {
                if (reader != null) reader.close();
                // If the camera is still opening, close it on the thread that receives its callback.
                handler.postDelayed(new Runnable() {
                    @Override
                    public void run() {
                        thread.quit();
                    }
                }, LINGER_MS);
            }
        });
    }
}
