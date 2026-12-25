package com.droidextend;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.Context;
import android.content.DialogInterface;
import android.content.Intent;
import android.content.res.ColorStateList;
import android.graphics.Typeface;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.RippleDrawable;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.text.InputFilter;
import android.text.InputType;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.KeyEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowManager;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputMethodManager;
import android.widget.Button;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.ProgressBar;
import android.widget.ScrollView;
import android.widget.TextView;
import android.widget.Toast;

import java.util.List;

/**
 * 无线连接页：局域网配对码、附近的电脑、已配对电脑与手动添加电脑。
 *
 * <p>All data on this screen comes live from {@link LanClient} (the UDP
 * discovery/pairing singleton): nothing here is simulated. The page only
 * talks to the phone's own LAN; it never opens a WiFi scan or asks for a
 * location / nearby-devices permission.
 *
 * <p>Flow: 「配对新电脑」 generates a 6-digit code valid for 120 s and the
 * phone starts announcing it. The PC enters the code, the phone derives the
 * key, verifies the proof, saves the pairing and answers pair_ok. A paired PC
 * gets a 「连接」 button which stores it as the active target and opens
 * {@link MainActivity} with {@link LanClient#EXTRA_WIRELESS}; 「断开」 stops
 * that stream; 「忘记」 deletes the local pairing.
 */
public class WirelessActivity extends Activity {

    // ---------------------------------------------------------------- palette
    private static final int BG = 0xFF0E0F12;
    private static final int SURFACE = 0xFF17181B;
    private static final int SURFACE_HI = 0xFF1E2024;
    private static final int FIELD = 0xFF141519;
    private static final int TEXT = 0xFFECECEC;
    private static final int DIM = 0xFF9EA1AA;
    private static final int FAINT = 0xFF6E7178;
    private static final int LINE = 0xFF26282C;
    private static final int LINE_STRONG = 0xFF313438;
    private static final int ACCENT = 0xFF3FD1A5;
    private static final int ON_ACCENT = 0xFF0E0F12;
    private static final int ERROR = 0xFFE06C65;
    private static final int WARN = 0xFFE0A93B;
    private static final int GOOD = 0xFF3FD1A5;

    private static final Typeface TYPE_REGULAR = Typeface.create("sans-serif", Typeface.NORMAL);
    private static final Typeface TYPE_MEDIUM = Typeface.create("sans-serif-medium", Typeface.NORMAL);
    private static final Typeface TYPE_MONO = Typeface.create("monospace", Typeface.BOLD);

    private static final String HELP_IDLE =
            "点「配对新电脑」生成 6 位配对码，在电脑端设备列表里输入";
    private static final String HELP_ACTIVE =
            "在电脑上打开 DroidExtend → 无线 → 这台手机 → 配对，输入上面的 6 位码";

    private static final int STYLE_PRIMARY = 0;
    private static final int STYLE_SECONDARY = 1;
    private static final int STYLE_DANGER = 2;

    private static final long TICK_MS = 500L;

    // ---------------------------------------------------------------- state
    private LanClient lan;
    private final Handler handler = new Handler(Looper.getMainLooper());

    private LinearLayout content;

    private TextView lanStatus;
    private TextView pairChip;
    private TextView codeView;
    private TextView countdownView;
    private ProgressBar pairProgress;
    private TextView pairHelp;
    private TextView pairMessage;
    private Button btnStart;
    private Button btnRefresh;
    private Button btnCancel;

    private TextView nearbyCount;
    private TextView nearbyEmpty;
    private LinearLayout nearbyContainer;

    private TextView pairedCount;
    private TextView pairedEmpty;
    private LinearLayout pairedContainer;

    private EditText manualInput;
    private Button btnAddManual;
    private TextView manualEmpty;
    private LinearLayout manualContainer;

    /** True while the previous refresh saw an open code window. */
    private boolean wasPairingActive;
    /** Message left on screen after the code window closed (success/expiry/lock). */
    private String idleNotice = "";
    private int idleNoticeColor = DIM;

    private String nearbySig = "";
    private String pairedSig = "";
    private String manualSig = "";

    private final Runnable ticker = new Runnable() {
        @Override public void run() {
            refresh();
            handler.postDelayed(this, TICK_MS);
        }
    };

    private final LanClient.Listener lanListener = new LanClient.Listener() {
        @Override public void onLanChanged() {
            refresh();
        }
    };

    // ---------------------------------------------------------------- lifecycle

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        // Keep the countdown readable while the user types the code on the PC.
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        lan = LanClient.get(this);
        buildUi();
    }

    @Override
    protected void onResume() {
        super.onResume();
        lan = LanClient.get(this);
        lan.addListener(lanListener);
        lan.start();
        handler.removeCallbacks(ticker);
        handler.post(ticker);
    }

    @Override
    protected void onPause() {
        handler.removeCallbacks(ticker);
        if (lan != null) {
            lan.removeListener(lanListener);
        }
        super.onPause();
    }

    @Override
    protected void onDestroy() {
        handler.removeCallbacksAndMessages(null);
        if (lan != null) {
            lan.removeListener(lanListener);
        }
        super.onDestroy();
    }

    // ---------------------------------------------------------------- drawing helpers

    private int dp(float value) {
        return Math.round(value * getResources().getDisplayMetrics().density);
    }

    private void setSp(TextView view, float sizeSp) {
        view.setTextSize(TypedValue.COMPLEX_UNIT_SP, sizeSp);
    }

    private GradientDrawable shape(int fillColor, int strokeColor, int strokeWidthPx, float radiusPx) {
        GradientDrawable g = new GradientDrawable();
        g.setShape(GradientDrawable.RECTANGLE);
        g.setColor(fillColor);
        g.setCornerRadius(radiusPx);
        if (strokeWidthPx > 0) {
            g.setStroke(strokeWidthPx, strokeColor);
        }
        return g;
    }

    private Drawable ripple(int fillColor, int strokeColor, float radiusPx, int rippleColor) {
        GradientDrawable normal = shape(fillColor, strokeColor, dp(1), radiusPx);
        GradientDrawable mask = shape(0xFFFFFFFF, 0, 0, radiusPx);
        return new RippleDrawable(ColorStateList.valueOf(rippleColor), normal, mask);
    }

    private TextView text(String value, float sizeSp, int color, boolean medium) {
        TextView t = new TextView(this);
        t.setText(value);
        setSp(t, sizeSp);
        t.setTextColor(color);
        t.setTypeface(medium ? TYPE_MEDIUM : TYPE_REGULAR);
        t.setIncludeFontPadding(false);
        return t;
    }

    private TextView chip(String value, int fg, int bg) {
        TextView t = new TextView(this);
        t.setText(value);
        setSp(t, 12f);
        t.setTypeface(TYPE_MEDIUM);
        t.setTextColor(fg);
        t.setBackground(shape(bg, 0, 0, dp(20)));
        t.setPadding(dp(11), dp(5), dp(11), dp(5));
        t.setIncludeFontPadding(false);
        t.setGravity(Gravity.CENTER);
        return t;
    }

    private void setChip(TextView view, String value, int fg, int bg) {
        view.setText(value);
        view.setTextColor(fg);
        view.setBackground(shape(bg, 0, 0, dp(20)));
    }

    private Button button(String label, int style) {
        Button b = new Button(this);
        b.setAllCaps(false);
        b.setText(label);
        setSp(b, 14f);
        b.setTypeface(TYPE_MEDIUM);
        b.setGravity(Gravity.CENTER);
        b.setIncludeFontPadding(false);
        b.setStateListAnimator(null);
        int fill;
        int stroke;
        int color;
        int rippleColor;
        if (style == STYLE_PRIMARY) {
            fill = ACCENT;
            stroke = ACCENT;
            color = ON_ACCENT;
            rippleColor = 0x40000000;
        } else if (style == STYLE_DANGER) {
            fill = SURFACE_HI;
            stroke = LINE_STRONG;
            color = ERROR;
            rippleColor = 0x40E06C65;
        } else {
            fill = SURFACE_HI;
            stroke = LINE_STRONG;
            color = TEXT;
            rippleColor = 0x33FFFFFF;
        }
        b.setTextColor(color);
        b.setBackground(ripple(fill, stroke, dp(23), rippleColor));
        b.setPadding(dp(20), 0, dp(20), 0);
        b.setMinWidth(dp(72));
        b.setMinimumWidth(dp(72));
        b.setMinHeight(dp(46));
        b.setMinimumHeight(dp(46));
        b.setLayoutParams(new LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, dp(46)));
        return b;
    }

    private Button smallButton(String label) {
        Button b = button(label, STYLE_SECONDARY);
        setSp(b, 12.5f);
        b.setPadding(dp(14), 0, dp(14), 0);
        b.setMinWidth(dp(56));
        b.setMinimumWidth(dp(56));
        b.setMinHeight(0);
        b.setMinimumHeight(0);
        b.setLayoutParams(new LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, dp(34)));
        return b;
    }

    private LinearLayout card() {
        LinearLayout c = new LinearLayout(this);
        c.setOrientation(LinearLayout.VERTICAL);
        c.setBackground(shape(SURFACE, LINE, dp(1), dp(18)));
        c.setPadding(dp(20), dp(18), dp(20), dp(20));
        return c;
    }

    private LinearLayout rowBox() {
        LinearLayout r = new LinearLayout(this);
        r.setOrientation(LinearLayout.VERTICAL);
        r.setBackground(shape(FIELD, LINE, dp(1), dp(12)));
        r.setPadding(dp(14), dp(12), dp(14), dp(12));
        return r;
    }

    private LinearLayout.LayoutParams top(int topDp) {
        LinearLayout.LayoutParams p = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        p.topMargin = dp(topDp);
        return p;
    }

    private LinearLayout.LayoutParams wrap() {
        return new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
    }

    // ---------------------------------------------------------------- layout

    private void buildUi() {
        ScrollView scroll = new ScrollView(this);
        scroll.setFillViewport(true);
        scroll.setBackgroundColor(BG);
        scroll.setVerticalScrollBarEnabled(false);

        FrameLayout outer = new FrameLayout(this);
        scroll.addView(outer, new ScrollView.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        content = new LinearLayout(this);
        content.setOrientation(LinearLayout.VERTICAL);
        int screenW = getResources().getDisplayMetrics().widthPixels;
        int columnW = Math.min(dp(780), Math.max(0, screenW - dp(24)));
        FrameLayout.LayoutParams columnLp = new FrameLayout.LayoutParams(
                columnW, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.CENTER_HORIZONTAL);
        content.setPadding(0, dp(16), 0, dp(36));
        outer.addView(content, columnLp);

        buildHeader();

        buildPairingCard();
        buildNearbyCard();
        buildPairedCard();
        buildManualCard();

        TextView footer = text("配对码与连接令牌只保存在这台手机上，不会写入日志。", 12f, FAINT, false);
        footer.setGravity(Gravity.CENTER);
        content.addView(footer, top(22));

        setContentView(scroll);
    }

    private void buildHeader() {
        LinearLayout header = new LinearLayout(this);
        header.setOrientation(LinearLayout.HORIZONTAL);
        header.setGravity(Gravity.CENTER_VERTICAL);

        TextView back = new TextView(this);
        back.setText("←");
        setSp(back, 24f);
        back.setTextColor(TEXT);
        back.setGravity(Gravity.CENTER);
        back.setIncludeFontPadding(false);
        back.setContentDescription("返回");
        back.setBackground(ripple(0x00000000, 0x00000000, dp(22), 0x33FFFFFF));
        back.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                finish();
            }
        });
        header.addView(back, new LinearLayout.LayoutParams(dp(44), dp(44)));

        TextView title = text("无线连接", 27f, TEXT, true);
        LinearLayout.LayoutParams titleLp = wrap();
        titleLp.leftMargin = dp(10);
        header.addView(title, titleLp);

        content.addView(header, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        TextView desc = text("让手机和电脑连接同一个 Wi\u2011Fi；无需数据线，无需开启无线调试",
                14f, DIM, false);
        desc.setLineSpacing(dp(3), 1f);
        LinearLayout.LayoutParams descLp = top(8);
        descLp.leftMargin = dp(4);
        content.addView(desc, descLp);

        lanStatus = text("", 12f, DIM, false);
        lanStatus.setLineSpacing(dp(2), 1f);
        LinearLayout.LayoutParams statusLp = top(10);
        statusLp.leftMargin = dp(4);
        content.addView(lanStatus, statusLp);
    }

    private void buildPairingCard() {
        LinearLayout c = card();
        LinearLayout.LayoutParams cardLp = top(18);
        content.addView(c, cardLp);

        LinearLayout titleRow = new LinearLayout(this);
        titleRow.setOrientation(LinearLayout.HORIZONTAL);
        titleRow.setGravity(Gravity.CENTER_VERTICAL);
        TextView title = text("配对码", 17f, TEXT, true);
        titleRow.addView(title, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        pairChip = chip("未开始", DIM, 0x1F9EA1AA);
        titleRow.addView(pairChip, wrap());
        c.addView(titleRow, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        codeView = new TextView(this);
        codeView.setText("— — —");
        setSp(codeView, 48f);
        codeView.setTypeface(TYPE_MONO);
        codeView.setTextColor(0xFF454952);
        codeView.setLetterSpacing(0.08f);
        codeView.setGravity(Gravity.CENTER);
        codeView.setIncludeFontPadding(false);
        codeView.setPadding(0, dp(10), 0, 0);
        c.addView(codeView, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        countdownView = text("剩余 120 秒", 14f, DIM, true);
        countdownView.setGravity(Gravity.CENTER);
        countdownView.setVisibility(View.GONE);
        c.addView(countdownView, top(8));

        pairProgress = new ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal);
        pairProgress.setMax(LanProtocol.PAIR_TTL_MS);
        pairProgress.setProgressTintList(ColorStateList.valueOf(ACCENT));
        pairProgress.setProgressBackgroundTintList(ColorStateList.valueOf(0x26FFFFFF));
        pairProgress.setVisibility(View.GONE);
        LinearLayout.LayoutParams progLp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, dp(4));
        progLp.topMargin = dp(12);
        c.addView(pairProgress, progLp);

        pairHelp = text(HELP_IDLE, 13f, DIM, false);
        pairHelp.setGravity(Gravity.CENTER);
        pairHelp.setLineSpacing(dp(3), 1f);
        c.addView(pairHelp, top(12));

        pairMessage = text("", 13f, ERROR, true);
        pairMessage.setGravity(Gravity.CENTER);
        pairMessage.setLineSpacing(dp(3), 1f);
        pairMessage.setVisibility(View.GONE);
        c.addView(pairMessage, top(9));

        LinearLayout buttons = new LinearLayout(this);
        buttons.setOrientation(LinearLayout.HORIZONTAL);
        buttons.setGravity(Gravity.CENTER);

        btnStart = button("配对新电脑", STYLE_PRIMARY);
        btnStart.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                beginPairing();
            }
        });
        buttons.addView(btnStart);

        btnRefresh = button("刷新配对码", STYLE_SECONDARY);
        btnRefresh.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                beginPairing();
            }
        });
        buttons.addView(btnRefresh);

        btnCancel = button("取消配对", STYLE_DANGER);
        btnCancel.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                // The user chose to leave; do not leave an "expired" notice behind.
                wasPairingActive = false;
                idleNotice = "";
                lan.cancelPairing();
                refresh();
            }
        });
        LinearLayout.LayoutParams cancelLp = wrap();
        cancelLp.leftMargin = dp(10);
        buttons.addView(btnCancel, cancelLp);

        LinearLayout.LayoutParams buttonsLp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        buttonsLp.topMargin = dp(14);
        buttonsLp.gravity = Gravity.CENTER_HORIZONTAL;
        c.addView(buttons, buttonsLp);
    }

    private void buildNearbyCard() {
        LinearLayout c = card();
        content.addView(c, top(16));

        LinearLayout titleRow = new LinearLayout(this);
        titleRow.setOrientation(LinearLayout.HORIZONTAL);
        titleRow.setGravity(Gravity.CENTER_VERTICAL);
        titleRow.addView(text("附近的电脑", 17f, TEXT, true),
                new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        nearbyCount = text("", 12f, DIM, false);
        titleRow.addView(nearbyCount, wrap());
        c.addView(titleRow, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        nearbyEmpty = text("暂未发现电脑。请确认电脑端 DroidExtend 已打开无线服务，并与手机连接同一个 Wi\u2011Fi。",
                13f, DIM, false);
        nearbyEmpty.setLineSpacing(dp(3), 1f);
        c.addView(nearbyEmpty, top(10));

        nearbyContainer = new LinearLayout(this);
        nearbyContainer.setOrientation(LinearLayout.VERTICAL);
        c.addView(nearbyContainer, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
    }

    private void buildPairedCard() {
        LinearLayout c = card();
        content.addView(c, top(16));

        LinearLayout titleRow = new LinearLayout(this);
        titleRow.setOrientation(LinearLayout.HORIZONTAL);
        titleRow.setGravity(Gravity.CENTER_VERTICAL);
        titleRow.addView(text("已配对电脑", 17f, TEXT, true),
                new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        pairedCount = text("", 12f, DIM, false);
        titleRow.addView(pairedCount, wrap());
        c.addView(titleRow, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        pairedEmpty = text("还没有配对的电脑。点上方「配对新电脑」生成配对码，再到电脑上输入。",
                13f, DIM, false);
        pairedEmpty.setLineSpacing(dp(3), 1f);
        c.addView(pairedEmpty, top(10));

        pairedContainer = new LinearLayout(this);
        pairedContainer.setOrientation(LinearLayout.VERTICAL);
        c.addView(pairedContainer, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
    }

    private void buildManualCard() {
        LinearLayout c = card();
        content.addView(c, top(16));

        c.addView(text("手动添加电脑", 17f, TEXT, true), new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        TextView sub = text("电脑不在同一个子网（例如跨网或 Tailscale）时，输入电脑的 IP 或 IP:端口；端口是发现端口，默认 27185。",
                12.5f, DIM, false);
        sub.setLineSpacing(dp(3), 1f);
        c.addView(sub, top(8));

        LinearLayout inputRow = new LinearLayout(this);
        inputRow.setOrientation(LinearLayout.HORIZONTAL);
        inputRow.setGravity(Gravity.CENTER_VERTICAL);

        manualInput = new EditText(this);
        manualInput.setHint("例如 192.168.1.20 或 192.168.1.20:27185");
        manualInput.setTextColor(TEXT);
        manualInput.setHintTextColor(FAINT);
        setSp(manualInput, 15f);
        manualInput.setTypeface(TYPE_REGULAR);
        manualInput.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI);
        manualInput.setImeOptions(EditorInfo.IME_ACTION_DONE);
        manualInput.setSingleLine(true);
        manualInput.setIncludeFontPadding(false);
        manualInput.setFilters(new InputFilter[] { new InputFilter.LengthFilter(64) });
        manualInput.setBackground(shape(FIELD, LINE_STRONG, dp(1), dp(12)));
        manualInput.setPadding(dp(14), 0, dp(14), 0);
        manualInput.setMinHeight(dp(46));
        manualInput.setMinimumHeight(dp(46));
        manualInput.setOnEditorActionListener(new TextView.OnEditorActionListener() {
            @Override public boolean onEditorAction(TextView v, int actionId, KeyEvent event) {
                if (actionId == EditorInfo.IME_ACTION_DONE) {
                    addManual();
                    return true;
                }
                return false;
            }
        });
        LinearLayout.LayoutParams inputLp = new LinearLayout.LayoutParams(0, dp(46), 1f);
        inputRow.addView(manualInput, inputLp);

        btnAddManual = button("添加", STYLE_SECONDARY);
        btnAddManual.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                addManual();
            }
        });
        LinearLayout.LayoutParams addLp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, dp(46));
        addLp.leftMargin = dp(10);
        inputRow.addView(btnAddManual, addLp);

        c.addView(inputRow, top(12));

        manualEmpty = text("还没有手动添加的电脑。", 13f, DIM, false);
        c.addView(manualEmpty, top(12));

        manualContainer = new LinearLayout(this);
        manualContainer.setOrientation(LinearLayout.VERTICAL);
        c.addView(manualContainer, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
    }

    // ---------------------------------------------------------------- actions

    private void beginPairing() {
        idleNotice = "";
        boolean ok = lan.startPairing();
        if (!ok) {
            String err = lan.lastError();
            idleNotice = "无法开启局域网发现" + (err == null || err.isEmpty() ? "" : "：" + err);
            idleNoticeColor = ERROR;
            Toast.makeText(this, idleNotice, Toast.LENGTH_SHORT).show();
        }
        wasPairingActive = lan.pairingActive();
        refresh();
    }

    private void addManual() {
        if (manualInput == null) {
            return;
        }
        String raw = manualInput.getText() == null ? "" : manualInput.getText().toString().trim();
        if (raw.isEmpty()) {
            Toast.makeText(this, "请输入电脑的 IP 或 IP:端口", Toast.LENGTH_SHORT).show();
            return;
        }
        if (!lan.addManualTarget(raw)) {
            Toast.makeText(this, "无法添加：请输入正确的 IP 或 IP:端口（端口 1–65535），重复的地址只需添加一次",
                    Toast.LENGTH_SHORT).show();
            return;
        }
        manualInput.setText("");
        InputMethodManager imm = (InputMethodManager) getSystemService(Context.INPUT_METHOD_SERVICE);
        if (imm != null) {
            imm.hideSoftInputFromWindow(manualInput.getWindowToken(), 0);
        }
        refresh();
    }

    private void connectPaired(final LanClient.Paired p) {
        if (p == null || !p.isUsable()) {
            Toast.makeText(this, "配对记录不完整，请「忘记」后重新配对", Toast.LENGTH_SHORT).show();
            return;
        }
        lan.connect(p);
        Intent stream = new Intent(this, MainActivity.class);
        stream.putExtra(LanClient.EXTRA_WIRELESS, true);
        startActivity(stream);
    }

    private void disconnectPaired(final LanClient.Paired p) {
        if (p == null) {
            return;
        }
        boolean streaming = lan.isStreaming(p.pcId);
        String active = lan.activePcId();
        boolean isActive = active != null && active.equals(p.pcId);
        if (streaming) {
            lan.setStreaming(p.pcId, false);
        }
        if (isActive) {
            lan.disconnect(p.pcId);
        }
        if (streaming || isActive) {
            // MainActivity listens for this in wireless mode and finishes
            // itself, which shuts the stream client and the touch client down.
            Intent stop = new Intent(LanClient.ACTION_DISCONNECT);
            stop.setPackage(getPackageName());
            sendBroadcast(stop);
        }
        refresh();
    }

    private void confirmForget(final LanClient.Paired p) {
        if (p == null) {
            return;
        }
        new AlertDialog.Builder(this)
                .setTitle("忘记这台电脑？")
                .setMessage("「" + p.pcName + "」(" + p.ip + ")\n忘记后需要重新配对才能再次无线连接。")
                .setNegativeButton("取消", null)
                .setPositiveButton("忘记", new DialogInterface.OnClickListener() {
                    @Override public void onClick(DialogInterface dialog, int which) {
                        doForget(p);
                    }
                })
                .show();
    }

    private void doForget(final LanClient.Paired p) {
        boolean streaming = lan.isStreaming(p.pcId);
        String active = lan.activePcId();
        boolean isActive = active != null && active.equals(p.pcId);
        if (streaming) {
            lan.setStreaming(p.pcId, false);
        }
        if (isActive) {
            lan.disconnect(p.pcId);
        }
        if (streaming || isActive) {
            Intent stop = new Intent(LanClient.ACTION_DISCONNECT);
            stop.setPackage(getPackageName());
            sendBroadcast(stop);
        }
        if (lan.forget(p.pcId)) {
            Toast.makeText(this, "已忘记「" + p.pcName + "」", Toast.LENGTH_SHORT).show();
        }
        refresh();
    }

    // ---------------------------------------------------------------- refresh

    private void refresh() {
        if (Looper.myLooper() != Looper.getMainLooper()) {
            handler.post(new Runnable() {
                @Override public void run() {
                    refreshOnMain();
                }
            });
            return;
        }
        refreshOnMain();
    }

    private void refreshOnMain() {
        if (content == null || lan == null) {
            return;
        }
        refreshLanStatus();
        refreshPairing();
        refreshNearby();
        refreshPaired();
        refreshManual();
    }

    private void refreshLanStatus() {
        if (lan.isRunning()) {
            int port = lan.boundPort();
            lanStatus.setText("● 局域网发现已开启 · UDP 端口 " + (port > 0 ? port : LanProtocol.DEFAULT_LAN_PORT)
                    + " · 正在寻找同一网络里的电脑");
            lanStatus.setTextColor(GOOD);
        } else {
            String err = lan.lastError();
            lanStatus.setText("● 局域网发现未开启" + (err == null || err.isEmpty() ? "" : "：" + err));
            lanStatus.setTextColor(ERROR);
        }
    }

    private void refreshPairing() {
        boolean active = lan.pairingActive();
        String outcome = lan.lastPairOutcome();
        if (outcome == null) {
            outcome = "";
        }
        if (active) {
            wasPairingActive = true;
        } else if (wasPairingActive) {
            wasPairingActive = false;
            if (outcome.startsWith("ok:")) {
                idleNotice = "已与「" + outcome.substring(3) + "」配对成功，可在下方「已配对电脑」里点「连接」";
                idleNoticeColor = GOOD;
            } else if (LanProtocol.REASON_LOCKED.equals(outcome)) {
                idleNotice = "配对码已作废：连续 5 次输入错误。请点「配对新电脑」重新生成配对码";
                idleNoticeColor = ERROR;
            } else if (LanProtocol.REASON_EXPIRED.equals(outcome)) {
                idleNotice = "配对码已过期，请点「配对新电脑」重新生成配对码";
                idleNoticeColor = WARN;
            } else if (LanProtocol.REASON_BUSY.equals(outcome)) {
                idleNotice = "保存配对失败，请重试";
                idleNoticeColor = ERROR;
            } else {
                idleNotice = "配对码已过期，请点「配对新电脑」重新生成配对码";
                idleNoticeColor = WARN;
            }
        }

        if (active) {
            String code = lan.pairingCode();
            codeView.setText(code == null ? "— — —" : code);
            codeView.setTextColor(ACCENT);
            int ms = Math.max(0, lan.pairingRemainingMillis());
            int secs = (int) Math.ceil(ms / 1000.0);
            int urgency = secs <= 20 ? WARN : DIM;
            countdownView.setVisibility(View.VISIBLE);
            countdownView.setText("剩余 " + secs + " 秒");
            countdownView.setTextColor(urgency);
            pairProgress.setVisibility(View.VISIBLE);
            pairProgress.setProgress(Math.min(ms, LanProtocol.PAIR_TTL_MS));
            pairProgress.setProgressTintList(ColorStateList.valueOf(secs <= 20 ? WARN : ACCENT));
            pairHelp.setText(HELP_ACTIVE);
            setChip(pairChip, "等待电脑输入", ACCENT, 0x263FD1A5);
            btnStart.setVisibility(View.GONE);
            btnRefresh.setVisibility(View.VISIBLE);
            btnCancel.setVisibility(View.VISIBLE);

            String msg = "";
            int msgColor = ERROR;
            if (LanProtocol.REASON_CODE.equals(outcome)) {
                msg = "配对码不正确，请在电脑上重新输入";
                msgColor = ERROR;
            } else if (LanProtocol.REASON_EXPIRED.equals(outcome)) {
                msg = "配对码已过期，请刷新配对码";
                msgColor = WARN;
            } else if (LanProtocol.REASON_LOCKED.equals(outcome)) {
                msg = "连续 5 次错误，配对码已作废，请刷新配对码";
                msgColor = ERROR;
            } else if (LanProtocol.REASON_BUSY.equals(outcome)) {
                msg = "正在处理其他配对请求，请稍后再试";
                msgColor = WARN;
            } else if (!outcome.isEmpty() && !outcome.startsWith("ok:")) {
                msg = "配对失败，请刷新配对码后重试";
                msgColor = ERROR;
            }
            if (msg.isEmpty()) {
                pairMessage.setVisibility(View.GONE);
            } else {
                pairMessage.setText(msg);
                pairMessage.setTextColor(msgColor);
                pairMessage.setVisibility(View.VISIBLE);
            }
        } else {
            codeView.setText("— — —");
            codeView.setTextColor(0xFF454952);
            countdownView.setVisibility(View.GONE);
            pairProgress.setVisibility(View.GONE);
            pairHelp.setText(HELP_IDLE);
            setChip(pairChip, "未开始", DIM, 0x1F9EA1AA);
            btnStart.setVisibility(View.VISIBLE);
            btnRefresh.setVisibility(View.GONE);
            btnCancel.setVisibility(View.GONE);
            if (idleNotice == null || idleNotice.isEmpty()) {
                pairMessage.setVisibility(View.GONE);
            } else {
                pairMessage.setText(idleNotice);
                pairMessage.setTextColor(idleNoticeColor);
                pairMessage.setVisibility(View.VISIBLE);
            }
        }
    }

    private void refreshNearby() {
        List<LanClient.Nearby> list = lan.nearby();
        StringBuilder sig = new StringBuilder();
        for (LanClient.Nearby n : list) {
            sig.append(n.id).append('|').append(n.name).append('|').append(n.ver).append('|')
                    .append(n.ip).append('|').append(n.lanPort).append('|').append(n.hostPort).append('|')
                    .append(n.touchPort).append('|').append(n.paired).append(';');
        }
        String nextSig = sig.toString();
        nearbyCount.setText(list.isEmpty() ? "" : list.size() + " 台");
        if (nextSig.equals(nearbySig)) {
            return;
        }
        nearbySig = nextSig;
        nearbyContainer.removeAllViews();
        nearbyEmpty.setVisibility(list.isEmpty() ? View.VISIBLE : View.GONE);
        int index = 0;
        for (LanClient.Nearby n : list) {
            nearbyContainer.addView(buildNearbyRow(n), index == 0 ? top(12) : top(8));
            index++;
        }
    }

    private View buildNearbyRow(final LanClient.Nearby n) {
        LinearLayout row = rowBox();

        LinearLayout line = new LinearLayout(this);
        line.setOrientation(LinearLayout.HORIZONTAL);
        line.setGravity(Gravity.CENTER_VERTICAL);

        LinearLayout left = new LinearLayout(this);
        left.setOrientation(LinearLayout.VERTICAL);
        TextView name = text(n.name == null || n.name.isEmpty() ? n.id : n.name, 16f, TEXT, true);
        left.addView(name, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        String ver = n.ver == null || n.ver.isEmpty() ? "" : "  ·  版本 " + n.ver;
        TextView meta = text(n.ip + ver, 12f, DIM, false);
        LinearLayout.LayoutParams metaLp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        metaLp.topMargin = dp(5);
        left.addView(meta, metaLp);
        line.addView(left, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));

        TextView badge;
        if (n.paired) {
            badge = chip("已配对", ACCENT, 0x263FD1A5);
        } else {
            badge = chip("未配对", DIM, 0x1F9EA1AA);
        }
        LinearLayout.LayoutParams chipLp = wrap();
        chipLp.leftMargin = dp(10);
        line.addView(badge, chipLp);
        row.addView(line, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        if (!n.paired) {
            TextView hint = text("先在手机生成配对码，再到电脑上配对", 12.5f, WARN, false);
            hint.setLineSpacing(dp(2), 1f);
            row.addView(hint, top(9));
        }
        return row;
    }

    private void refreshPaired() {
        final List<LanClient.Paired> list = lan.paired();
        final String activeId = lan.activePcId();
        StringBuilder sig = new StringBuilder();
        sig.append("active=").append(activeId == null ? "-" : activeId).append(';');
        for (LanClient.Paired p : list) {
            sig.append(p.pcId).append('|').append(p.pcName).append('|').append(p.ip).append('|')
                    .append(p.online).append('|').append(p.connected).append('|').append(p.isUsable())
                    .append('|').append(p.pcId.equals(activeId)).append(';');
        }
        String nextSig = sig.toString();
        pairedCount.setText(list.isEmpty() ? "" : list.size() + " 台");
        if (nextSig.equals(pairedSig)) {
            return;
        }
        pairedSig = nextSig;
        pairedContainer.removeAllViews();
        pairedEmpty.setVisibility(list.isEmpty() ? View.VISIBLE : View.GONE);
        int index = 0;
        for (final LanClient.Paired p : list) {
            pairedContainer.addView(buildPairedRow(p, activeId), index == 0 ? top(12) : top(8));
            index++;
        }
    }

    private View buildPairedRow(final LanClient.Paired p, final String activeId) {
        LinearLayout row = rowBox();

        LinearLayout line = new LinearLayout(this);
        line.setOrientation(LinearLayout.HORIZONTAL);
        line.setGravity(Gravity.CENTER_VERTICAL);

        LinearLayout left = new LinearLayout(this);
        left.setOrientation(LinearLayout.VERTICAL);
        left.addView(text(p.pcName == null || p.pcName.isEmpty() ? p.pcId : p.pcName, 16f, TEXT, true),
                new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        TextView meta = text(p.ip, 12f, DIM, false);
        LinearLayout.LayoutParams metaLp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        metaLp.topMargin = dp(5);
        left.addView(meta, metaLp);
        line.addView(left, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));

        boolean streaming = p.connected;
        TextView status = chip(streaming ? "● 已连接" : "● 未连接",
                streaming ? ACCENT : FAINT, streaming ? 0x263FD1A5 : 0x149EA1AA);
        LinearLayout.LayoutParams chipLp = wrap();
        chipLp.leftMargin = dp(10);
        line.addView(status, chipLp);
        row.addView(line, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        LinearLayout actions = new LinearLayout(this);
        actions.setOrientation(LinearLayout.HORIZONTAL);
        actions.setGravity(Gravity.CENTER_VERTICAL);

        Button connect = button("连接", STYLE_PRIMARY);
        connect.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                connectPaired(p);
            }
        });
        if (streaming) {
            connect.setVisibility(View.GONE);
        }
        actions.addView(connect);

        Button disconnect = button("断开", STYLE_SECONDARY);
        boolean canDisconnect = streaming || (activeId != null && activeId.equals(p.pcId));
        disconnect.setEnabled(canDisconnect);
        disconnect.setAlpha(canDisconnect ? 1f : 0.38f);
        disconnect.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                disconnectPaired(p);
            }
        });
        LinearLayout.LayoutParams disconnectLp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, dp(46));
        disconnectLp.leftMargin = dp(10);
        actions.addView(disconnect, disconnectLp);

        Button forget = button("忘记", STYLE_DANGER);
        forget.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                confirmForget(p);
            }
        });
        LinearLayout.LayoutParams forgetLp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, dp(46));
        forgetLp.leftMargin = dp(10);
        actions.addView(forget, forgetLp);

        row.addView(actions, top(12));
        return row;
    }

    private void refreshManual() {
        final List<LanClient.Manual> list = lan.manualTargets();
        StringBuilder sig = new StringBuilder();
        for (LanClient.Manual m : list) {
            sig.append(m.host).append(':').append(m.port).append('|').append(m.discovered).append('|').append(m.name).append('|')
                    .append(m.ver).append('|').append(m.pcId).append('|').append(m.paired).append(';');
        }
        String nextSig = sig.toString();
        if (nextSig.equals(manualSig)) {
            return;
        }
        manualSig = nextSig;
        manualContainer.removeAllViews();
        manualEmpty.setVisibility(list.isEmpty() ? View.VISIBLE : View.GONE);
        int index = 0;
        for (final LanClient.Manual m : list) {
            manualContainer.addView(buildManualRow(m), index == 0 ? top(12) : top(8));
            index++;
        }
    }

    private View buildManualRow(final LanClient.Manual m) {
        LinearLayout row = rowBox();
        String addr = m.host + ":" + m.port;

        LinearLayout line = new LinearLayout(this);
        line.setOrientation(LinearLayout.HORIZONTAL);
        line.setGravity(Gravity.CENTER_VERTICAL);

        LinearLayout left = new LinearLayout(this);
        left.setOrientation(LinearLayout.VERTICAL);
        left.addView(text(addr, 15f, TEXT, true),
                new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        if (m.discovered) {
            String label = m.name == null || m.name.isEmpty() ? m.pcId : m.name;
            String ver = m.ver == null || m.ver.isEmpty() ? "" : "  ·  版本 " + m.ver;
            TextView meta = text(label + ver, 12f, DIM, false);
            LinearLayout.LayoutParams metaLp = new LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
            metaLp.topMargin = dp(5);
            left.addView(meta, metaLp);
        }
        line.addView(left, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));

        TextView state;
        if (m.paired) {
            state = chip("已配对", ACCENT, 0x263FD1A5);
        } else if (m.discovered) {
            state = chip("已发现", ACCENT, 0x263FD1A5);
        } else {
            state = chip("等待响应", DIM, 0x1F9EA1AA);
        }
        LinearLayout.LayoutParams stateLp = wrap();
        stateLp.leftMargin = dp(10);
        line.addView(state, stateLp);
        row.addView(line, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        if (!m.paired) {
            TextView hint = text(m.discovered
                            ? "已发现这台电脑，但尚未配对：请在电脑端 DroidExtend 中配对该手机"
                            : "尚未配对：请确认电脑端正在运行无线服务，并在电脑端配对该手机",
                    12.5f, WARN, false);
            hint.setLineSpacing(dp(2), 1f);
            row.addView(hint, top(8));
        }

        LinearLayout bottom = new LinearLayout(this);
        bottom.setOrientation(LinearLayout.HORIZONTAL);
        bottom.setGravity(Gravity.END);
        Button remove = smallButton("移除");
        remove.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                lan.removeManualTarget(m.host, m.port);
                refresh();
            }
        });
        bottom.addView(remove);
        row.addView(bottom, top(8));
        return row;
    }
}
