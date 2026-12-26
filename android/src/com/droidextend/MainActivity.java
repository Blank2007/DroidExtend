package com.droidextend;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.DialogInterface;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.pm.ActivityInfo;
import android.content.res.Configuration;
import android.graphics.Color;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.PowerManager;
import android.view.Display;
import android.view.Gravity;
import android.view.MotionEvent;
import android.view.Surface;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.view.View;
import android.view.ViewConfiguration;
import android.view.ViewGroup;
import android.view.WindowManager;
import android.widget.FrameLayout;

/**
 * DroidExtend receiver: renders the PC's virtual second screen and sends
 * touches back to it.
 *
 * The PC side is reachable on 127.0.0.1:<port> because the Windows app installs
 * an `adb reverse` tunnel over the USB cable - no Wi-Fi, no pairing.  A Wi-Fi
 * session (selected by the persisted link mode and a paired PC) instead talks
 * to the paired PC's LAN address and authenticates with the pairing token.
 * Video arrives on 27183 by default, this screen's touches leave on 27184.
 *
 * There is no layout XML anywhere in this app.  The cast screen is hand-built:
 *
 *     VideoSurface   the decoded picture, letterboxed or cropped
 *     HudView        the live link read-out, status text and the gear (drawn, not laid out)
 *     CastPanel      the display settings panel, a separate Activity opened by
 *                    the gear; it polls the process-wide {@link Live} snapshot
 *
 * The overlay only claims the gear button; every other touch falls through to
 * the picture, because a floating window that ate taps would make the desktop
 * unusable.
 */
public class MainActivity extends Activity implements SurfaceHolder.Callback {

    private static final String TAG = "DroidExtend";

    /** Same-process broadcast from CastPanelActivity: the stored link mode changed. */
    public static final String ACTION_RELOAD_LINK = "com.droidextend.action.RELOAD_LINK";

    /** Must match HOST_PORT in the Windows app. */
    private static final int PORT = 27183;

    /** Two-finger tap: how long and how still it has to be to count. */
    private static final long TAP_MS = 300;
    private static final float TAP_SLOP = 24f;

    /**
     * Hold this long without moving and it is a right click, the way every
     * other remote-desktop client on a touch screen does it.  Matches
     * ViewConfiguration.getLongPressTimeout().
     */
    private static final long LONG_PRESS_MS = 500;

    /**
     * Launch hook for automation: adb shell am start --es touch_secret <64hex>
     * overrides the stored touch-auth key for this run only (never persisted).
     */
    private static final String EXTRA_TOUCH_SECRET = "touch_secret";

    /** Grace period between losing the stream and quitting, when enabled. */
    private static final long AUTO_EXIT_DELAY_MS = 5000;

    private final Handler mainHandler = new Handler(Looper.getMainLooper());
    /** Pending "link lost -> finish()" task, or null when none is scheduled. */
    private Runnable autoExitTask;
    /** True while the link is down after having been up (until reconnect). */
    private boolean linkDown;

    private VideoSurface surfaceView;
    private HudView hud;
    private VideoDecoder decoder;
    private StreamClient client;
    private InputClient input;
    private PowerManager.WakeLock wakeLock;
    private Prefs prefs;
    private FrameLayout root;
    private boolean started;
    /** Last streaming flag handled on the UI thread; a false -> true edge checks for updates. */
    private boolean wasStreaming;
    /** Set in onDestroy so stream callbacks queued behind it cannot touch the next session's Live. */
    private volatile boolean ended;
    /** "PC name · ip:port" for Live.peer; "USB" on the cabled path. */
    private String livePeer = "";
    private BroadcastReceiver screenReceiver;
    /** The frame rate the host announced, 0 until the first handshake. */
    private int streamFps;
    /** #1: true while the terms dialog is up, so a second surface cannot stack two. */
    private boolean privacyAsking;
    /** Canonical 64-hex touch-auth key held by this run, or null for legacy behaviour. */
    private String touchSecret;
    /** True when the persisted link mode and active pairing route this run over Wi-Fi. */
    private boolean wirelessMode;
    private String wirelessPcId;
    private String wirelessHost;
    private int wirelessHostPort;
    private String wirelessToken;
    private boolean wirelessReceiverRegistered;
    /** Separate from the wireless-only disconnect receiver: reload is registered on every transport. */
    private boolean reloadReceiverRegistered;
    /** Video width from the last DXS handshake, 0 until known; scales scroll deltas. */
    private int videoWidth;

    /**
     * A SurfaceView that keeps the stream's aspect ratio.
     *
     * Two modes, both of which make touch mapping trivial because the view *is*
     * the picture:
     *
     *   contain  the picture fits inside the screen; the leftover edge is black
     *   cover    the picture fills the screen; the overflow is cropped by the
     *            parent, and because the view is centred the visible region is
     *            exactly the middle of the picture, so normalising a touch by
     *            getWidth()/getHeight() still lands in the right place
     */
    private static class VideoSurface extends SurfaceView {
        private float aspect = 16f / 9f;
        private boolean fill = true;

        VideoSurface(Context c) {
            super(c);
        }

        void setAspect(float a) {
            if (a > 0.05f && Math.abs(a - aspect) > 0.001f) {
                aspect = a;
                requestLayout();
            }
        }

        float getAspect() {
            return aspect;
        }

        void setFill(boolean on) {
            if (fill != on) {
                fill = on;
                requestLayout();
            }
        }

        @Override
        protected void onMeasure(int widthSpec, int heightSpec) {
            int w = MeasureSpec.getSize(widthSpec);
            int h = MeasureSpec.getSize(heightSpec);
            if (w > 0 && h > 0 && aspect > 0f) {
                if (fill) {
                    if (w / (float) h > aspect) {
                        h = Math.round(w / aspect);
                    } else {
                        w = Math.round(h * aspect);
                    }
                } else {
                    if (w / (float) h > aspect) {
                        w = Math.round(h * aspect);
                    } else {
                        h = Math.round(w / aspect);
                    }
                }
            }
            setMeasuredDimension(Math.max(1, w), Math.max(1, h));
        }
    }

    // -- touch gesture state -------------------------------------------------
    private int gesture;                 // 0 idle, 1 one finger, 2 two fingers
    private float lastCx, lastCy;        // two-finger centroid, in video pixels
    private float startCx, startCy;
    private long gestureStart;
    /** Where the current one-finger gesture landed, in view coordinates. */
    private float downX, downY;
    /** Set once the finger has moved past touchSlop; a drag, not a tap. */
    private boolean dragging;
    /** Set when the long press already sent its right click. */
    private boolean longPressed;
    /**
     * How far a finger may wander before a tap becomes a drag -- the platform's
     * own touch slop, in the platform's own units.
     *
     * Windows has a drag threshold of a few pixels, and every real finger
     * wobbles more than that the moment it lands.  Without a dead zone the
     * tiniest tremor turns a click into a drag: files get moved instead of
     * opened, windows get dragged instead of focused.
     */
    private int touchSlop;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        ended = false;
        prefs = new Prefs(this);
        // Apply the language before any text is built: every label goes through
        // Lang.t(), so setting it later would leave the window half translated.
        Lang.set(Lang.resolve(prefs.lang(), getResources().getConfiguration().locale));
        AppLog.init(this);
        AppLog.setEnabled(prefs.logging());
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        hideSystemUi();
        // Before anything is laid out: the manifest still says landscape, and
        // this is what overrides it for the run.
        applyOrientation();

        root = new FrameLayout(this);
        root.setBackgroundColor(Color.BLACK);
        touchSlop = ViewConfiguration.get(this).getScaledTouchSlop();

        surfaceView = new VideoSurface(this);
        surfaceView.setFill(videoFill());
        surfaceView.getHolder().addCallback(this);
        surfaceView.setOnTouchListener(new View.OnTouchListener() {
            @Override public boolean onTouch(View v, MotionEvent e) {
                return handleTouch(e);
            }
        });
        FrameLayout.LayoutParams vp = new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT);
        vp.gravity = Gravity.CENTER;
        root.addView(surfaceView, vp);

        hud = new HudView(this);
        hud.setPanelWanted(prefs.showHud());
        hud.setHudItems(prefs.hudItems());
        hud.setGearFraction(prefs.gearX(), prefs.gearY());
        hud.setGearSize(prefs.gearSize());
        hud.setListener(new HudView.Listener() {
            @Override public void onGear() {
                startActivity(new Intent(MainActivity.this, CastPanelActivity.class));
            }

            @Override public void onGearMoved(float fx, float fy) {
                prefs.setGear(fx, fy);
            }
        });
        root.addView(hud, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        setContentView(root);
        decoder = new VideoDecoder();
        // Anything the decoder finds worth saying goes up the wire into the
        // PC's log.  The phone has no log file a user can go and find, and
        // "black picture, no idea why" is exactly the report that needs one:
        // measured on a Huawei tablet, the same build streamed perfectly to a
        // Xiaomi phone and showed nothing there, with the PC log claiming
        // everything was fine.
        decoder.setSink(new VideoDecoder.Sink() {
            @Override public void onEvent(String msg) {
                StreamClient c = client;
                if (c != null) {
                    c.note(msg);
                }
            }

            @Override public void onNeedKeyframe() {
                StreamClient c = client;
                if (c != null) {
                    c.requestKeyframe();
                }
            }
        });
        // The persisted link mode decides the transport: Wi-Fi talks to the PC
        // that the cast panel marked active, using its pairing token as the
        // touch-auth key. With no usable pairing, or with USB selected, the
        // path below stays USB. EXTRA_WIRELESS is still accepted as a launch
        // hook; onResume normalises it to the stored preference.
        wirelessMode = false;
        wirelessPcId = null;
        wirelessHost = null;
        wirelessHostPort = 0;
        wirelessToken = null;
        Intent launchIntent = getIntent();
        boolean wantWireless = Prefs.LINK_WIFI.equals(prefs.linkMode())
                || (launchIntent != null && launchIntent.getBooleanExtra(LanClient.EXTRA_WIRELESS, false));
        LanClient.Paired wireless = null;
        if (wantWireless) {
            wireless = LanClient.get(this).activePairing();
            if (wireless != null && wireless.isUsable()) {
                wirelessMode = true;
                wirelessPcId = wireless.pcId;
                wirelessHost = wireless.ip;
                wirelessHostPort = wireless.hostPort;
                wirelessToken = wireless.tokenHex;
            }
        }
        if (wirelessMode) {
            input = new InputClient(wirelessHost, wireless.touchPort, wirelessToken);
            byte[] parsed = TouchAuth.parseSecret(wirelessToken);
            touchSecret = parsed == null ? null : TouchAuth.formatSecret(parsed);
        } else {
            input = new InputClient("127.0.0.1", InputClient.PORT);
            touchSecret = chooseInitialSecret();
            input.setSecret(touchSecret);
        }
        registerScreenReceiver();
        // CastPanelActivity changes the stored link mode and asks this paused
        // activity to rebuild without closing the panel. Registered for both
        // transports; the package-scoped broadcast stays inside this app.
        IntentFilter reloadFilter = new IntentFilter(ACTION_RELOAD_LINK);
        if (Build.VERSION.SDK_INT >= 33) {
            registerReceiver(reloadReceiver, reloadFilter, Context.RECEIVER_NOT_EXPORTED);
        } else {
            registerReceiver(reloadReceiver, reloadFilter);
        }
        reloadReceiverRegistered = true;
        if (wirelessMode) {
            // Keep discovery alive while streaming (online status, forget requests).
            LanClient.get(this).start();
            IntentFilter wirelessFilter = new IntentFilter(LanClient.ACTION_DISCONNECT);
            if (Build.VERSION.SDK_INT >= 33) {
                registerReceiver(wirelessReceiver, wirelessFilter, Context.RECEIVER_NOT_EXPORTED);
            } else {
                registerReceiver(wirelessReceiver, wirelessFilter);
            }
            wirelessReceiverRegistered = true;
        }
        // Publish this session to the cast panel / settings page. Only the UI
        // thread writes these; reset() first so numbers from an earlier cast
        // can never be shown as this one's.
        hud.setWireless(wirelessMode);
        Live.reset();
        Live.active = true;
        Live.wireless = wirelessMode;
        livePeer = wirelessMode ? wirelessPeerLabel(wireless) : "USB";
        Live.peer = livePeer;

        PowerManager pm = (PowerManager) getSystemService(Context.POWER_SERVICE);
        if (pm != null) {
            wakeLock = pm.newWakeLock(PowerManager.SCREEN_DIM_WAKE_LOCK, "droidextend:stream");
            wakeLock.setReferenceCounted(false);
        }
        AppLog.i("main  启动 v" + versionName() + "  fill=" + prefs.fill()
                + " hud=" + prefs.showHud() + " log=" + prefs.logging()
                + " gear=" + prefs.gearX() + "," + prefs.gearY()
                + " size=" + prefs.gearSize() + " orient=" + prefs.orientation()
                + " portrait=" + portraitNow()
                + " autoExit=" + prefs.autoExit()
                + " auth=" + (touchSecret == null ? "off"
                        : "key:" + TouchAuth.fingerprint(TouchAuth.parseSecret(touchSecret)))
                + (wirelessMode ? " wireless=lan" : ""));
        // "自动检查更新" covers launching the app as well as connecting: launch
        // checks are throttled (recreated activities must not query again),
        // connection checks always run.
        UpdatePrompt.onLaunch(this);
    }

    private String versionName() {
        try {
            return getPackageManager().getPackageInfo(getPackageName(), 0).versionName;
        } catch (Exception e) {
            return "?";
        }
    }

    private void hideSystemUi() {
        View decor = getWindow().getDecorView();
        decor.setSystemUiVisibility(
                View.SYSTEM_UI_FLAG_LAYOUT_STABLE
                        | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
                        | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                        | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                        | View.SYSTEM_UI_FLAG_FULLSCREEN
                        | View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY);
    }

    /**
     * Turn the screen the way the preference asks.
     *
     * The manifest says sensorLandscape, which is what every version before
     * 1.8.6 did and why a tablet standing up still showed a sideways desktop.
     * FULL_USER follows the device (and allows the upside-down positions too);
     * the two fixed values are for people who keep the tablet in one place.
     */
    private void applyOrientation() {
        String mode = prefs.orientation();
        int want;
        if (Prefs.ORIENT_PORTRAIT.equals(mode)) {
            want = ActivityInfo.SCREEN_ORIENTATION_SENSOR_PORTRAIT;
        } else if (Prefs.ORIENT_LANDSCAPE.equals(mode)) {
            want = ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE;
        } else {
            want = ActivityInfo.SCREEN_ORIENTATION_FULL_USER;
        }
        try {
            if (getRequestedOrientation() != want) {
                setRequestedOrientation(want);
            }
        } catch (Throwable t) {
            AppLog.i("main  设置方向失败: " + t);
        }
    }

    /** True while the tablet is standing up. */
    private boolean portraitNow() {
        return getResources().getConfiguration().orientation
                == Configuration.ORIENTATION_PORTRAIT;
    }

    /**
     * Whether the picture should be cropped to fill the panel.
     *
     * Landscape keeps the user's choice -- cropping a few pixels off a wide
     * desktop is worth losing the bars.  Portrait never crops: the desktop is
     * wide, the panel is tall, and filling would throw away the left and right
     * thirds of the picture.  Fit beats fill there by a mile.
     */
    private boolean videoFill() {
        return !portraitNow() && prefs.fill();
    }

    private void syncFill() {
        if (surfaceView != null) {
            surfaceView.setFill(videoFill());
        }
    }

    @Override
    public void onConfigurationChanged(Configuration cfg) {
        super.onConfigurationChanged(cfg);
        // configChanges keeps the activity alive across a rotation, so nothing
        // here re-runs by itself: the picture would stay cropped, and the HUD
        // would hold on to pixels laid out for the old orientation.
        syncFill();
        StreamClient c = client;
        if (c != null) {
            c.setPortrait(cfg.orientation == Configuration.ORIENTATION_PORTRAIT);
        }
        if (streamFps > 0) {
            requestFrameRate(streamFps);
        }
        AppLog.i("main  旋转后 orientation=" + cfg.orientation
                + " fill=" + videoFill() + " " + cfg.screenWidthDp + "x" + cfg.screenHeightDp);
    }

    /**
     * Display preferences now live in CastPanelActivity. It runs in front of
     * this paused activity, so whatever the user changed there is picked up on
     * the way back instead of needing a new cast session.
     */
    @Override
    protected void onResume() {
        super.onResume();
        if (prefs == null) {
            return;
        }
        if (hud != null) {
            hud.setPanelWanted(prefs.showHud());
            hud.setHudItems(prefs.hudItems());
            hud.setGearFraction(prefs.gearX(), prefs.gearY());
            hud.setGearSize(prefs.gearSize());
        }
        syncFill();
        applyOrientation();
        // The link mode and the chosen pairing can change while the cast panel
        // is in front of this paused activity. Rebuild the socket stack for the
        // new selection instead of letting the old transport keep running.
        // On the first resume after onCreate both sides agree, so this is a
        // no-op then and cannot loop.
        LanClient.Paired active = LanClient.get(this).activePairing();
        boolean wantWireless = Prefs.LINK_WIFI.equals(prefs.linkMode())
                && active != null && active.isUsable();
        boolean same = wantWireless == wirelessMode && (!wantWireless
                || (active.pcId.equals(wirelessPcId) && active.ip.equals(wirelessHost)
                        && active.hostPort == wirelessHostPort && active.tokenHex.equals(wirelessToken)));
        if (!same) {
            // Drop any one-shot launch extra so the rebuilt instance follows
            // the persisted transport rather than forcing wireless again.
            setIntent(new Intent(this, MainActivity.class));
            recreate();
            return;
        }
        // A touch key saved or cleared on the detailed settings page applies to
        // the live sender as soon as the page is dismissed.  The wireless path
        // derives its secret from the pairing token and never uses this one; a
        // launch extra stays a per-run override for automation.
        if (!wirelessMode && (getIntent() == null || !getIntent().hasExtra(EXTRA_TOUCH_SECRET))) {
            byte[] stored = TouchAuth.parseSecret(prefs.touchSecret());
            String canonical = stored == null ? null : TouchAuth.formatSecret(stored);
            if (canonical == null ? touchSecret != null : !canonical.equals(touchSecret)) {
                applyTouchSecret(canonical);
            }
        }
    }

    /** Label shown by CastPanelActivity: "PC name · ip:port". */
    private static String wirelessPeerLabel(LanClient.Paired p) {
        if (p == null) {
            return "";
        }
        String name = p.pcName == null ? "" : p.pcName.trim();
        String host = p.ip == null ? "" : p.ip.trim();
        String where = host + ":" + p.hostPort;
        return name.isEmpty() ? where : name + " · " + where;
    }

    @Override
    public void onWindowFocusChanged(boolean hasFocus) {
        super.onWindowFocusChanged(hasFocus);
        if (hasFocus) {
            hideSystemUi();
            // Coming back from the background, the system may have picked a
            // different panel mode while we were gone; say it again.
            if (streamFps > 0) {
                requestFrameRate(streamFps);
            }
        }
    }

    // ------------------------------------------------------------- touch -> PC
    private float nx(float viewX) {
        float w = Math.max(surfaceView.getWidth(), 1);
        return viewX / w;
    }

    private float ny(float viewY) {
        float h = Math.max(surfaceView.getHeight(), 1);
        return viewY / h;
    }

    /**
     * Where a tap is released.
     *
     * A tap releases where it went down, not wherever the finger had drifted
     * to by the time it came up.  The dead zone already stops that drift from
     * moving the cursor, but the release still went to the drifted spot: a few
     * pixels of nudge on whatever small thing was under the finger, and enough
     * to push two taps outside the little rectangle Windows insists both of
     * them land inside before it will call them a double click.  A real drag
     * still ends wherever the finger actually is.
     *
     * (getX() is pointer 0, which is the finger that went down first in every
     * case these two are called from.)
     */
    private float tapUpX(MotionEvent e) {
        return nx(dragging ? e.getX() : downX);
    }

    private float tapUpY(MotionEvent e) {
        return ny(dragging ? e.getY() : downY);
    }

    /**
     * Two-finger centroid in raw view pixels on both axes.
     *
     * 2.4.9 scaled X by the stream aspect ratio here and left Y in view
     * pixels, which made horizontal scrolling aspect times more sensitive
     * than vertical. Both axes are converted together at send time via
     * {@link TouchMath#scrollDelta}, keeping the right-click tap threshold in
     * one unit as well.
     */
    private float twoX(MotionEvent e) {
        return TouchMath.centroid(e.getX(0), e.getX(1));
    }

    private float twoY(MotionEvent e) {
        return TouchMath.centroid(e.getY(0), e.getY(1));
    }

    /**
     * Hold still and it is a right click -- the gesture every other
     * remote-desktop client on a touch screen uses.
     *
     * The left button goes up first.  The PC has been holding it down since the
     * initial ACTION_DOWN, and a right click on top of a held left button is a
     * different thing entirely (Windows reads it as a drag).
     */
    private final Runnable longPress = new Runnable() {
        @Override public void run() {
            if (gesture != 1 || dragging || longPressed) {
                return;
            }
            longPressed = true;
            input.touch(InputClient.UP, nx(downX), ny(downY));
            input.touch(InputClient.RCLICK, nx(downX), ny(downY));
            AppLog.i("touch long press -> right click at " + downX + "," + downY);
        }
    };

    private boolean handleTouch(MotionEvent e) {
        if (input == null || !started) {
            return true;
        }
        // One line per gesture boundary: cheap, and the only way to tell a dead
        // touch path from a dead tunnel when something goes wrong in the field.
        if (e.getActionMasked() == MotionEvent.ACTION_DOWN
                || e.getActionMasked() == MotionEvent.ACTION_POINTER_DOWN
                || e.getActionMasked() == MotionEvent.ACTION_UP
                || e.getActionMasked() == MotionEvent.ACTION_POINTER_UP) {
            AppLog.i("touch action=" + e.getActionMasked() + " ptrs=" + e.getPointerCount()
                    + " at " + e.getX() + "," + e.getY()
                    + " view=" + surfaceView.getWidth() + "x" + surfaceView.getHeight());
        }
        int action = e.getActionMasked();
        switch (action) {
            case MotionEvent.ACTION_DOWN:
                gesture = 1;
                dragging = false;
                longPressed = false;
                downX = e.getX();
                downY = e.getY();
                input.touch(InputClient.DOWN, nx(downX), ny(downY));
                surfaceView.postDelayed(longPress, LONG_PRESS_MS);
                return true;

            case MotionEvent.ACTION_POINTER_DOWN:
                // A second finger arrived: the drag we started is over, and
                // from here on this is a scroll (or a right-click tap).
                surfaceView.removeCallbacks(longPress);
                if (gesture == 1 && !longPressed) {
                    input.touch(InputClient.UP, tapUpX(e), tapUpY(e));
                }
                gesture = 2;
                lastCx = twoX(e);
                lastCy = twoY(e);
                startCx = lastCx;
                startCy = lastCy;
                gestureStart = System.currentTimeMillis();
                return true;

            case MotionEvent.ACTION_MOVE:
                if (e.getPointerCount() >= 2) {
                    if (gesture != 2) {
                        gesture = 2;
                        lastCx = twoX(e);
                        lastCy = twoY(e);
                        startCx = lastCx;
                        startCy = lastCy;
                        gestureStart = System.currentTimeMillis();
                        return true;
                    }
                    float mx = twoX(e);
                    float my = twoY(e);
                    // Centroid deltas are view pixels; convert both axes with
                    // the same stream-pixels-per-view-pixel scale (M3).
                    int scaleW = videoWidth;
                    int viewW = surfaceView.getWidth();
                    float dx = TouchMath.scrollDelta(mx - lastCx, scaleW, viewW);
                    float dy = TouchMath.scrollDelta(my - lastCy, scaleW, viewW);
                    lastCx = mx;
                    lastCy = my;
                    if (Math.abs(dx) > 0.5f || Math.abs(dy) > 0.5f) {
                        input.scroll(dx, dy);
                    }
                } else if (gesture == 1) {
                    if (!dragging) {
                        if (Math.hypot(e.getX() - downX, e.getY() - downY) <= touchSlop) {
                            // Still a tap.  A finger is never perfectly still when
                            // it lands, and forwarding that tremor is what makes a
                            // click come out as a drag on the PC.
                            return true;
                        }
                        dragging = true;
                        surfaceView.removeCallbacks(longPress);
                    }
                    if (!longPressed) {
                        input.touch(InputClient.MOVE, nx(e.getX()), ny(e.getY()));
                    }
                }
                return true;

            case MotionEvent.ACTION_POINTER_UP:
                if (gesture == 2) {
                    long ms = System.currentTimeMillis() - gestureStart;
                    float moved = Math.abs(lastCx - startCx) + Math.abs(lastCy - startCy);
                    if (ms < TAP_MS && moved < TAP_SLOP) {
                        input.touch(InputClient.RCLICK, nx(e.getX(0)), ny(e.getY(0)));
                    }
                    gesture = 0;
                }
                return true;

            case MotionEvent.ACTION_UP:
            case MotionEvent.ACTION_CANCEL:
                surfaceView.removeCallbacks(longPress);
                if (gesture == 1 && !longPressed) {
                    input.touch(InputClient.UP, tapUpX(e), tapUpY(e));
                }
                gesture = 0;
                dragging = false;
                longPressed = false;
                return true;

            default:
                return true;
        }
    }

    // ------------------------------------------------------------- surface
    @Override
    public void surfaceCreated(SurfaceHolder holder) {
        decoder.setSurface(holder.getSurface());
        noteSurface(holder, "created");
        startClientOnce();
        if (streamFps > 0) {
            requestFrameRate(streamFps);
        }
    }

    @Override
    public void surfaceChanged(SurfaceHolder holder, int format, int width, int height) {
        decoder.setSurface(holder.getSurface());
        // A changed aspect ratio (the mirror stream is 16:9, the extended
        // screen 3:2) makes the SurfaceView relayout, and on some vendor ROMs
        // that replaces the Surface under the decoder.  Saying so out loud is
        // the difference between "we cannot reproduce it" and "there it is".
        noteSurface(holder, "changed to " + width + "x" + height);
        startClientOnce();
    }

    @Override
    public void surfaceDestroyed(SurfaceHolder holder) {
        noteSurface(holder, "destroyed");
        decoder.setSurface((Surface) null);
    }

    /** Log a SurfaceHolder transition to both logcat and the PC's log. */
    private void noteSurface(SurfaceHolder holder, String what) {
        String msg = "surface " + what;
        try {
            android.graphics.Rect f = holder.getSurfaceFrame();
            if (f != null) {
                msg += " frame=" + f.width() + "x" + f.height();
            }
            Surface s = holder.getSurface();
            msg += " valid=" + (s != null && s.isValid());
        } catch (Throwable ignored) { }
        AppLog.i(msg);
        if (decoder != null) {
            decoder.logEvent(msg);
        }
    }

    /**
     * #1: the terms, once, before anything is captured or sent.
     *
     * Not cancellable, and declining closes the activity -- there is no "later"
     * on offer, because later would mean running without them.
     */
    private void askPrivacy() {
        new AlertDialog.Builder(this)
                .setTitle(Terms.title())
                .setMessage(Terms.body())
                .setCancelable(false)
                .setPositiveButton(Terms.agree(), new DialogInterface.OnClickListener() {
                    @Override
                    public void onClick(DialogInterface dialog, int which) {
                        prefs.setPrivacy(Terms.VERSION);
                        privacyAsking = false;
                        AppLog.i("已接受使用条款与隐私说明 v" + Terms.VERSION);
                        startClientOnce();
                    }
                })
                .setNegativeButton(Terms.decline(), new DialogInterface.OnClickListener() {
                    @Override
                    public void onClick(DialogInterface dialog, int which) {
                        AppLog.i("没有同意使用条款，退出。");
                        finish();
                    }
                })
                .show();
    }

    /** Hold the screen awake while the picture is up. */
    private void ensureAwake() {
        if (wakeLock == null || wakeLock.isHeld()) {
            return;
        }
        try {
            wakeLock.acquire();
        } catch (Throwable ignored) { }
    }

    /** Let the tablet dim while the link is down; nothing quits. */
    private void releaseWake() {
        if (wakeLock == null || !wakeLock.isHeld()) {
            return;
        }
        try { wakeLock.release(); } catch (Throwable ignored) { }
    }

    /**
     * Quit five seconds after the link goes down, when the user has not turned
     * that off.  onLinkLost() calls this once per outage; a reconnect
     * (onStatus streaming=true) or turning the switch off cancels the task.
     */
    private void scheduleAutoExit() {
        cancelAutoExit();
        if (prefs == null || !prefs.autoExit() || isFinishing()) {
            return;
        }
        autoExitTask = new Runnable() {
            @Override public void run() {
                autoExitTask = null;
                if (isFinishing() || prefs == null || !prefs.autoExit()) {
                    return;
                }
                AppLog.i("auto  连接断开 5 秒，自动退出");
                finish();
            }
        };
        mainHandler.postDelayed(autoExitTask, AUTO_EXIT_DELAY_MS);
    }

    private void cancelAutoExit() {
        if (autoExitTask != null) {
            mainHandler.removeCallbacks(autoExitTask);
            autoExitTask = null;
        }
    }

    private void startClientOnce() {
        if (started) {
            return;
        }
        if (Terms.needsAccept(prefs.privacy())) {
            if (!privacyAsking) {
                privacyAsking = true;
                askPrivacy();
            }
            return;
        }
        started = true;
        try {
            if (wakeLock != null) {
                wakeLock.acquire();
            }
        } catch (Throwable ignored) { }
        if (input != null) {
            input.start();
        }
        StreamClient.Listener streamListener = new StreamClient.Listener() {
            @Override public void onStatus(final String text, final boolean streaming) {
                runOnUiThread(new Runnable() {
                    @Override
                    public void run() {
                        if (ended) {
                            return;
                        }
                        boolean becameStreaming = streaming && !wasStreaming;
                        wasStreaming = streaming;
                        // The screen may have been let go while the link was
                        // down (releaseWake); a picture means hold it again.
                        if (streaming) {
                            linkDown = false;
                            cancelAutoExit();
                            ensureAwake();
                        }
                        if (hud != null) {
                            hud.setStatus(text, streaming);
                        }
                        Live.status = text == null ? "" : text;
                        Live.streaming = streaming;
                        if (streaming) {
                            Live.linkLost = false;
                        }
                        if (wirelessMode) {
                            LanClient.get(MainActivity.this).setStreaming(wirelessPcId, streaming);
                        }
                        if (becameStreaming) {
                            UpdatePrompt.onConnected(MainActivity.this);
                        }
                    }
                });
            }

            @Override public void onVideoSize(final int w, final int h, final int fps) {
                runOnUiThread(new Runnable() {
                    @Override public void run() {
                        if (ended) {
                            return;
                        }
                        Live.videoW = w;
                        Live.videoH = h;
                        Live.videoFps = fps;
                        if (surfaceView != null && w > 0 && h > 0) {
                            videoWidth = w;
                            surfaceView.setAspect(w / (float) h);
                        }
                        requestFrameRate(fps);
                    }
                });
            }

            @Override public void onStats(final Stats s) {
                // The panel rate is a property of the phone, not of the link;
                // it is filled in here because only the Activity has a Context.
                if (s.screenHz <= 0) {
                    s.screenHz = panelHz();
                }
                final Stats snap = s.copy();
                runOnUiThread(new Runnable() {
                    @Override public void run() {
                        if (ended) {
                            return;
                        }
                        Live.stats = snap;
                        if (hud != null) {
                            hud.setStats(snap);
                        }
                    }
                });
            }

            @Override public void onNote(final String note) {
                runOnUiThread(new Runnable() {
                    @Override public void run() {
                        if (ended) {
                            return;
                        }
                        Live.note = note == null ? "" : note;
                        if (hud != null) {
                            hud.setNote(note);
                        }
                    }
                });
            }

            @Override public void onDisconnected() {
                // 2.4.9: the app stays.  Quitting here is what made a pulled
                // cable need a fresh press of 开始投屏 even after the link came
                // back on its own -- the reader was already retrying, so
                // finishing only threw that away.  All this does now is let
                // the tablet dim while it waits.
                runOnUiThread(new Runnable() {
                    @Override
                    public void run() {
                        if (ended) {
                            return;
                        }
                        AppLog.i("和电脑端的连接断了一会儿了，先松开屏幕，继续等它回来");
                        releaseWake();
                    }
                });
            }

            @Override public void onLinkLost() {
                runOnUiThread(new Runnable() {
                    @Override
                    public void run() {
                        if (ended) {
                            return;
                        }
                        linkDown = true;
                        Live.linkLost = true;
                        scheduleAutoExit();
                    }
                });
            }
        };
        if (wirelessMode) {
            client = new StreamClient(wirelessHost, wirelessHostPort, decoder, streamListener,
                    currentPanelHz(), wirelessToken);
        } else {
            client = new StreamClient("127.0.0.1", PORT, decoder, streamListener, currentPanelHz());
        }
        if (wirelessMode) {
            client.setWireless(true);
        }
        client.setPortrait(portraitNow());
        client.start();
        AppLog.i("client started");
    }

    /**
     * Ask the panel to run at the rate the stream is produced at.
     *
     * Nothing else does, and the default is not "the fastest": measured on a
     * 144 Hz phone fed a 144 fps stream, this app declared no frame rate, so
     * SurfaceFlinger settled on 50 Hz and two frames out of three were decoded
     * and never composited -- the overlay reported 143 rendered frames while
     * the panel updated 50 times a second.  Declaring the rate, together with
     * the matching display mode, is what makes the compositor pick a faster
     * panel mode.
     */
    private void requestFrameRate(int fps) {
        if (fps <= 0) {
            return;
        }
        streamFps = fps;
        try {
            Display d = getWindowManager().getDefaultDisplay();
            WindowManager.LayoutParams lp = getWindow().getAttributes();
            Display.Mode want = pickMode(d, fps);
            boolean changed = false;
            if (want != null) {
                if (Build.VERSION.SDK_INT >= 23 && lp.preferredDisplayModeId != want.getModeId()) {
                    lp.preferredDisplayModeId = want.getModeId();
                    changed = true;
                }
                if (Math.abs(lp.preferredRefreshRate - want.getRefreshRate()) > 0.01f) {
                    lp.preferredRefreshRate = want.getRefreshRate();
                    changed = true;
                }
            }
            if (changed) {
                getWindow().setAttributes(lp);
            }
            // Android 11+ can also declare the content rate on the surface
            // itself.  The window hint above is what picks the mode; this one
            // keeps the layer's frame-rate override right while the stream
            // runs, and it still works on ROMs that ignore the window hint.
            if (Build.VERSION.SDK_INT >= 30 && surfaceView != null) {
                Surface s = surfaceView.getHolder().getSurface();
                if (s != null && s.isValid()) {
                    s.setFrameRate(fps, Surface.FRAME_RATE_COMPATIBILITY_FIXED_SOURCE);
                }
            }
            AppLog.i("display " + fps + "fps -> mode "
                    + (want == null ? "?"
                    : want.getModeId() + "@" + Math.round(want.getRefreshRate())
                    + (changed ? " requested" : " already set"))
                    + ", panel now " + Math.round(d.getRefreshRate()) + "Hz");
        } catch (Throwable t) {
            AppLog.w("request frame rate failed: " + t);
        }
    }

    /**
     * The display mode closest to `fps`, preferring the faster one on a tie.
     *
     * A mode faster than the stream repeats a frame now and then; a slower one
     * drops frames, which is the one that looks bad.  Either is better than the
     * system's own choice for an app that declares nothing.
     */
    private Display.Mode pickMode(Display d, int fps) {
        if (Build.VERSION.SDK_INT < 23) {
            return null;
        }
        Display.Mode[] modes = d.getSupportedModes();
        if (modes == null || modes.length == 0) {
            return null;
        }
        Display.Mode best = modes[0];
        for (int i = 1; i < modes.length; i++) {
            float a = Math.abs(modes[i].getRefreshRate() - fps);
            float b = Math.abs(best.getRefreshRate() - fps);
            if (a < b - 0.01f
                    || (Math.abs(a - b) <= 0.01f && modes[i].getRefreshRate() > best.getRefreshRate())) {
                best = modes[i];
            }
        }
        return best;
    }

    /**
     * The refresh rate this panel is really running at, or 0 when it cannot be
     * read.
     *
     * This is what the host is told in the hello, so it can match the capture
     * rate to the screen instead of to the fps the user happened to pick.
     *
     * The mode table is the wrong source: it advertises a 144 Hz mode on this
     * panel, but MIUI never selects it for an ordinary app -- measured, dumpsys
     * display stays pinned at peakRefreshRate=120 while getSupportedModes()
     * still lists 144.  Reporting the table maximum makes the PC encode 144
     * fps into a 120 Hz panel, which is the stutter this handshake exists to
     * remove: the decoder runs out of throughput, the socket backlogs, and the
     * app jumps from keyframe to keyframe every few seconds.
     */
    private int currentPanelHz() {
        try {
            int hz = (int) Math.round(panelHz());
            return hz >= 24 && hz <= 300 ? hz : 0;
        } catch (Throwable t) {
            return 0;
        }
    }

    /**
     * The panel's current refresh rate, or 0 when it cannot be read.
     *
     * This is not the stream rate: the PC captures at whatever fps is
     * configured, and the phone decodes at that rate regardless of how fast the
     * screen refreshes.  The overlay shows both so the two are not confused.
     */
    private double panelHz() {
        try {
            Display d = getWindowManager().getDefaultDisplay();
            return d.getRefreshRate();
        } catch (Throwable t) {
            return 0;
        }
    }

    /**
     * Tell the PC when the phone's screen goes off or comes back.
     *
     * The stream itself does not stop when the screen goes off -- Android just
     * stops compositing -- so without this the PC shows a frozen frame and has
     * no idea why.  Both are protected system broadcasts, which is why no
     * export flag is needed on API 33+.
     */
    private void registerScreenReceiver() {
        screenReceiver = new BroadcastReceiver() {
            @Override
            public void onReceive(Context context, Intent intent) {
                if (input == null) {
                    return;
                }
                String action = intent.getAction();
                if (Intent.ACTION_SCREEN_OFF.equals(action)) {
                    input.notice(InputClient.SCREEN_OFF);
                } else if (Intent.ACTION_SCREEN_ON.equals(action)) {
                    input.notice(InputClient.SCREEN_ON);
                }
            }
        };
        IntentFilter filter = new IntentFilter();
        filter.addAction(Intent.ACTION_SCREEN_OFF);
        filter.addAction(Intent.ACTION_SCREEN_ON);
        registerReceiver(screenReceiver, filter);
    }

    @Override
    protected void onPause() {
        super.onPause();
        if (isFinishing()) {
            stopStream();
        }
    }

    /** Cast panel's "断开" broadcast: stop the stream and leave the activity. */
    private final BroadcastReceiver wirelessReceiver = new BroadcastReceiver() {
        @Override public void onReceive(Context context, Intent intent) {
            if (intent == null || !LanClient.ACTION_DISCONNECT.equals(intent.getAction())) {
                return;
            }
            finish();
        }
    };

    /** Cast panel's link selector: rebuild in place instead of closing the panel. */
    private final BroadcastReceiver reloadReceiver = new BroadcastReceiver() {
        @Override public void onReceive(Context context, Intent intent) {
            if (intent == null || !ACTION_RELOAD_LINK.equals(intent.getAction())
                    || isFinishing() || isDestroyed()) {
                return;
            }
            // Drop any one-shot launch extra (such as EXTRA_WIRELESS) so the new
            // instance follows the stored link mode on the first pass and
            // onResume's consistency check does not request a second recreate.
            setIntent(new Intent(MainActivity.this, MainActivity.class));
            recreate();
        }
    };

    @Override
    protected void onDestroy() {
        ended = true;
        Live.active = false;
        Live.streaming = false;
        if (wirelessReceiverRegistered) {
            try {
                unregisterReceiver(wirelessReceiver);
            } catch (Throwable ignored) {
                // Already gone -- nothing to undo.
            }
            wirelessReceiverRegistered = false;
        }
        if (reloadReceiverRegistered) {
            try {
                unregisterReceiver(reloadReceiver);
            } catch (Throwable ignored) {
                // Already gone -- nothing to undo.
            }
            reloadReceiverRegistered = false;
        }
        if (screenReceiver != null) {
            try {
                unregisterReceiver(screenReceiver);
            } catch (Throwable ignored) {
                // Already gone -- nothing to undo.
            }
            screenReceiver = null;
        }
        cancelAutoExit();
        mainHandler.removeCallbacksAndMessages(null);
        stopStream();
        super.onDestroy();
    }

    private void stopStream() {
        // Only the first caller gets to say goodbye: onPause and onDestroy both
        // land here when the user backs out, and the PC should hear it once.
        boolean wasStarted = started;
        started = false;
        if (client != null) {
            client.shutdown();
            client = null;
        }
        if (input != null) {
            if (wasStarted) {
                // Without the flush the record we just queued dies with the
                // socket, which is exactly the "the app vanished" message the
                // PC needs to distinguish this from a yanked cable.
                input.notice(InputClient.APP_GONE);
                input.flush(400);
            }
            input.stop();
        }
        if (decoder != null) {
            decoder.reset();
        }
        if (wakeLock != null && wakeLock.isHeld()) {
            try { wakeLock.release(); } catch (Throwable ignored) { }
        }
        if (wirelessMode) {
            LanClient.get(this).setStreaming(wirelessPcId, false);
        }
    }

    // ------------------------------------------------------- touch auth
    private String chooseInitialSecret() {
        // A launch extra is a per-run override for automation; it never
        // overwrites what the user stored in settings.
        Intent intent = getIntent();
        if (intent != null && intent.hasExtra(EXTRA_TOUCH_SECRET)) {
            byte[] parsed = TouchAuth.parseSecret(intent.getStringExtra(EXTRA_TOUCH_SECRET));
            return parsed == null ? null : TouchAuth.formatSecret(parsed);
        }
        byte[] stored = TouchAuth.parseSecret(prefs.touchSecret());
        return stored == null ? null : TouchAuth.formatSecret(stored);
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        if (intent != null && intent.getBooleanExtra(LanClient.EXTRA_WIRELESS, false)) {
            LanClient.Paired wanted = LanClient.get(this).activePairing();
            boolean same = wirelessMode && wanted != null && wanted.isUsable()
                    && wanted.pcId.equals(wirelessPcId)
                    && wanted.ip.equals(wirelessHost)
                    && wanted.hostPort == wirelessHostPort
                    && wanted.tokenHex.equals(wirelessToken);
            if (!same) {
                // This instance is still on the USB path or on another PC's
                // session, or the same PC was re-paired with a new token.
                // Replace it so onCreate wires the newly chosen one; the
                // pairing itself stays untouched by teardown.
                finish();
                startActivity(intent);
                return;
            }
        }
        if (intent != null && intent.hasExtra(EXTRA_TOUCH_SECRET)) {
            byte[] parsed = TouchAuth.parseSecret(intent.getStringExtra(EXTRA_TOUCH_SECRET));
            applyTouchSecret(parsed == null ? null : TouchAuth.formatSecret(parsed));
        }
    }

    /** Install a canonical key (or null) in memory and on the live sender. */
    private void applyTouchSecret(String canonical) {
        touchSecret = canonical;
        if (input != null) {
            input.setSecret(canonical);
        }
        AppLog.i("auth  触摸认证密钥已" + (canonical == null ? "清除" : "设置")
                + " fp=" + (canonical == null ? "-"
                        : TouchAuth.fingerprint(TouchAuth.parseSecret(canonical))));
    }

    @Override
    public void onBackPressed() {
        stopStream();
        super.onBackPressed();
    }
}
