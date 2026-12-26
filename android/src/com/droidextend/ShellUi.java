package com.droidextend;

import android.content.Context;
import android.content.res.ColorStateList;
import android.graphics.Typeface;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.RippleDrawable;
import android.text.SpannableStringBuilder;
import android.text.Spanned;
import android.text.style.AbsoluteSizeSpan;
import android.text.style.ForegroundColorSpan;
import android.text.style.TypefaceSpan;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.Button;
import android.widget.CheckBox;
import android.widget.EditText;
import android.widget.ImageButton;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.RadioButton;
import android.widget.RadioGroup;
import android.widget.TextView;
import android.widget.Toast;

import java.util.ArrayList;
import java.util.Locale;

/**
 * Building blocks for the phone-side pages (detailed settings, the cast
 * settings sheet and the pairing code dialog).
 *
 * <p>The look follows the host window's dark, quiet palette (the same tokens
 * as rust/dx-shell/web/style.css: #0E0F12 window, #17181B card, #ECECEC text,
 * #9EA1AA secondary, #26282C hairline) instead of the earlier Material sheet.
 * What stays Material is the behaviour: native check boxes, radio buttons,
 * text fields and ripples, only tinted onto a neutral charcoal accent.
 *
 * <p>No method here reads or writes a setting: the activities own the
 * {@link Prefs} writes and pass plain values in.  The HUD helpers at the
 * bottom format a {@link Stats} snapshot exactly the way {@link HudView}
 * draws it, so the standalone panel's read-out cannot drift from the real
 * overlay.
 */
final class ShellUi {

    interface Pick {
        void onPick(int index);
    }

    // The host window's dark palette (see res/values/colors.xml).
    static final int BG = 0xFF0E0F12;
    static final int SURFACE = 0xFF17181B;
    static final int SURFACE_HI = 0xFF1E2024;
    static final int FIELD = 0xFF141519;
    static final int LINE = 0xFF26282C;
    static final int LINE2 = 0xFF313438;
    static final int HAIR = 0xFF232529;
    static final int TEXT = 0xFFECECEC;
    static final int DIM = 0xFF9EA1AA;
    static final int FAINT = 0xFF6E7178;
    static final int ACCENT = 0xFF3FD1A5;
    static final int GREEN = 0xFF10A37F;
    static final int BTN = 0xFFF5F7FA;
    static final int ON_ACCENT = 0xFF0E0F12;
    static final int ERROR = 0xFFE5484D;
    static final int HUD_BG = 0xFF0B0C0F;
    static final int HUD_FG = 0xFFECECEC;
    static final int HUD_DIM = 0xFF9EA1AA;
    /** The latency dot colours of the real overlay (res/values/colors.xml). */
    static final int HUD_GOOD = 0xFF3FD1A5;
    static final int HUD_WARN = 0xFFE0A93B;
    static final int HUD_BAD = 0xFFE06C65;
    /** The lifted fill of the selected tab in a segmented switch. */
    static final int SEG_ON = 0xFF26292E;
    /**
     * Text left of a value in a row, in dp: the host settings' label column.
     * 148dp keeps the longest labels ("把按钮放回右上角", "Settings button
     * size", "Check for updates") on one line in a 640dp settings column.
     */
    static final int LABEL_COL_DP = 148;
    /** Horizontal inset of a row inside a card, in dp. */
    static final int ROW_PAD_DP = 14;

    private static final Typeface MEDIUM = Typeface.create("sans-serif-medium", Typeface.NORMAL);
    private static final Typeface REGULAR = Typeface.create("sans-serif", Typeface.NORMAL);

    // Native controls keep their platform drawing; only the tint is ours:
    // a neutral outline until checked, then the one accent colour.
    private static final ColorStateList CONTROL_TINT = new ColorStateList(
            new int[][]{ { android.R.attr.state_checked }, {} },
            new int[]{ ACCENT, 0xFF8A8E97 });

    final Context ctx;

    ShellUi(Context ctx) {
        this.ctx = ctx;
    }

    int dp(float v) {
        return Math.round(v * ctx.getResources().getDisplayMetrics().density);
    }

    /** A rounded rectangle used as a background.  No stroke when strokeColor is 0. */
    GradientDrawable round(int fill, float radiusDp, int strokeColor) {
        return round(fill, radiusDp, strokeColor, 1f);
    }

    GradientDrawable round(int fill, float radiusDp, int strokeColor, float strokeDp) {
        GradientDrawable g = new GradientDrawable();
        g.setColor(fill);
        g.setCornerRadius(dp(radiusDp));
        if (strokeColor != 0) {
            g.setStroke(Math.max(1, dp(strokeDp)), strokeColor);
        }
        return g;
    }

    /**
     * The dark glass well behind a HUD preview: a slightly lifted charcoal top
     * fading into near-black with a hairline edge.  It is only the preview
     * backdrop -- the real overlay draws its read-out straight over the cast
     * picture, and the same {@link #hudSnapshot} formats both.
     */
    GradientDrawable hudWindow() {
        GradientDrawable g = new GradientDrawable(
                GradientDrawable.Orientation.TL_BR, new int[]{0xFF1A1D23, 0xFF0A0B0D});
        g.setCornerRadius(dp(8f));
        g.setStroke(Math.max(1, dp(1)), LINE);
        return g;
    }

    /** A rounded surface that answers a press with a ripple. */
    Drawable ripple(int fill, float radiusDp, int rippleColor) {
        return ripple(fill, radiusDp, 0, rippleColor);
    }

    Drawable ripple(int fill, float radiusDp, int strokeColor, int rippleColor) {
        GradientDrawable content = round(fill, radiusDp, strokeColor);
        GradientDrawable mask = round(0xFFFFFFFF, radiusDp, 0);
        return new RippleDrawable(ColorStateList.valueOf(rippleColor), content, mask);
    }

    TextView text(CharSequence s, float sp, int color, boolean medium) {
        TextView t = new TextView(ctx);
        t.setText(s);
        t.setTextSize(TypedValue.COMPLEX_UNIT_SP, sp);
        t.setTextColor(color);
        t.setTypeface(medium ? MEDIUM : REGULAR);
        return t;
    }

    /** Body copy under a control: small, secondary grey. */
    TextView hint(String s) {
        TextView t = text(s, 12f, DIM, false);
        t.setLineSpacing(0, 1.22f);
        return t;
    }

    /** The smallest print: disclaimers and file paths. */
    TextView footnote(String s) {
        TextView t = text(s, 11.5f, FAINT, false);
        t.setLineSpacing(0, 1.2f);
        return t;
    }

    /** The small secondary heading that sits above a sub-group ("屏幕方向"). */
    TextView segTitle(String s) {
        TextView t = text(s, 11.5f, DIM, true);
        t.setPadding(0, dp(10), 0, dp(2));
        return t;
    }

    /** A sub-heading inside a card, aligned with the row padding. */
    TextView subTitle(String s) {
        TextView t = text(s, 12.5f, DIM, true);
        t.setPadding(dp(ROW_PAD_DP), dp(9), dp(ROW_PAD_DP), dp(1));
        return t;
    }

    /** A quiet charcoal card with a hairline border: one settings group. */
    LinearLayout card() {
        LinearLayout c = new LinearLayout(ctx);
        c.setOrientation(LinearLayout.VERTICAL);
        c.setBackground(round(SURFACE, 10f, LINE));
        c.setClipToOutline(true);
        return c;
    }

    /**
     * A settings row: muted label in the left column, light value right
     * aligned, plus a chevron when the row opens something.  Rows that do
     * nothing are plain text; rows that act carry a restrained ripple.
     */
    LinearLayout valueRow(String label, String value, View.OnClickListener onClick) {
        LinearLayout row = new LinearLayout(ctx);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setPadding(dp(ROW_PAD_DP), dp(6), dp(onClick != null ? 8 : ROW_PAD_DP), dp(6));
        row.setMinimumHeight(dp(44));
        TextView k = text(label, 13.5f, TEXT, false);
        row.addView(k, new LinearLayout.LayoutParams(dp(LABEL_COL_DP), ViewGroup.LayoutParams.WRAP_CONTENT));
        row.addView(new View(ctx), new LinearLayout.LayoutParams(0, 1, 1f));
        TextView v = text(value, 12.5f, DIM, false);
        v.setGravity(Gravity.END);
        v.setSingleLine(true);
        row.addView(v, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        if (onClick != null) {
            row.setBackground(ripple(0, 0f, 0x16FFFFFF));
            row.setClickable(true);
            row.setOnClickListener(onClick);
            ImageView chev = new ImageView(ctx);
            chev.setImageResource(R.drawable.ic_chevron_right);
            chev.setImageTintList(ColorStateList.valueOf(FAINT));
            LinearLayout.LayoutParams cl = new LinearLayout.LayoutParams(dp(16), dp(16));
            cl.leftMargin = dp(3);
            row.addView(chev, cl);
        }
        return row;
    }

    /**
     * A label and its control in the same two-column grid as {@link #valueRow}:
     * the host settings' label column with the widget in the value column.
     */
    LinearLayout labeledRow(String label, View control) {
        LinearLayout row = new LinearLayout(ctx);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setPadding(dp(ROW_PAD_DP), dp(4), dp(8), dp(4));
        row.setMinimumHeight(dp(44));
        TextView k = text(label, 13.5f, TEXT, false);
        row.addView(k, new LinearLayout.LayoutParams(dp(LABEL_COL_DP), ViewGroup.LayoutParams.WRAP_CONTENT));
        row.addView(control, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        return row;
    }

    /**
     * A native Material check box (real tick, real state animation), dark
     * neutral until checked and the accent colour once on.
     */
    CheckBox checkRow(String label, boolean on) {
        return checkRow(label, on, 0);
    }

    CheckBox checkRow(String label, boolean on, int padHDp) {
        CheckBox cb = new CheckBox(ctx);
        cb.setText(label);
        cb.setTextSize(TypedValue.COMPLEX_UNIT_SP, 13.5f);
        cb.setTextColor(TEXT);
        cb.setChecked(on);
        cb.setButtonTintList(CONTROL_TINT);
        cb.setGravity(Gravity.CENTER_VERTICAL);
        cb.setMinHeight(dp(42));
        cb.setMinimumHeight(dp(42));
        cb.setPadding(dp(padHDp), 0, dp(padHDp), 0);
        cb.setBackground(ripple(0, 8f, 0x12FFFFFF));
        return cb;
    }

    /**
     * A Material radio row: single choice within a line, drawn with native
     * RadioButtons in the accent tint.  Buttons keep their natural width with
     * a fixed gap, the way the host's radio groups line up.  Returns the group.
     */
    LinearLayout radioRow(String[] labels, int checked, final Pick pick) {
        final RadioGroup group = new RadioGroup(ctx);
        group.setOrientation(RadioGroup.HORIZONTAL);
        final RadioButton[] buttons = new RadioButton[labels.length];
        for (int i = 0; i < labels.length; i++) {
            RadioButton rb = new RadioButton(ctx);
            rb.setId(View.generateViewId());
            rb.setText(labels[i]);
            rb.setTextSize(TypedValue.COMPLEX_UNIT_SP, 13.5f);
            rb.setTextColor(TEXT);
            rb.setButtonTintList(CONTROL_TINT);
            rb.setSingleLine(true);
            rb.setGravity(Gravity.CENTER_VERTICAL);
            rb.setMinHeight(dp(40));
            rb.setMinimumHeight(dp(40));
            rb.setPadding(0, 0, 0, 0);
            RadioGroup.LayoutParams lp = new RadioGroup.LayoutParams(
                    ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
            if (i < labels.length - 1) {
                lp.rightMargin = dp(16);
            }
            group.addView(rb, lp);
            buttons[i] = rb;
        }
        if (checked >= 0 && checked < labels.length) {
            group.check(buttons[checked].getId());
        }
        group.setOnCheckedChangeListener(new RadioGroup.OnCheckedChangeListener() {
            @Override public void onCheckedChanged(RadioGroup g, int id) {
                for (int i = 0; i < buttons.length; i++) {
                    if (buttons[i].getId() == id && pick != null) {
                        pick.onPick(i);
                    }
                }
            }
        });
        return group;
    }

    /**
     * The same native radio group stacked in one column: used in a narrow
     * window where a long set of choices would not fit on a line beside its
     * label (the four settings-button sizes on a portrait phone).
     */
    LinearLayout radioColumn(String[] labels, int checked, final Pick pick) {
        final RadioGroup group = new RadioGroup(ctx);
        group.setOrientation(RadioGroup.VERTICAL);
        final RadioButton[] buttons = new RadioButton[labels.length];
        for (int i = 0; i < labels.length; i++) {
            RadioButton rb = new RadioButton(ctx);
            rb.setId(View.generateViewId());
            rb.setText(labels[i]);
            rb.setTextSize(TypedValue.COMPLEX_UNIT_SP, 13.5f);
            rb.setTextColor(TEXT);
            rb.setButtonTintList(CONTROL_TINT);
            rb.setGravity(Gravity.CENTER_VERTICAL);
            rb.setMinHeight(dp(40));
            rb.setMinimumHeight(dp(40));
            rb.setPadding(0, 0, 0, 0);
            group.addView(rb, new RadioGroup.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
            buttons[i] = rb;
        }
        if (checked >= 0 && checked < labels.length) {
            group.check(buttons[checked].getId());
        }
        group.setOnCheckedChangeListener(new RadioGroup.OnCheckedChangeListener() {
            @Override public void onCheckedChanged(RadioGroup g, int id) {
                for (int i = 0; i < buttons.length; i++) {
                    if (buttons[i].getId() == id && pick != null) {
                        pick.onPick(i);
                    }
                }
            }
        });
        return group;
    }

    /**
     * A segmented switch: a dark trough holding equal tabs, the chosen one
     * lifted with a lighter charcoal fill and the accent ink.  Used for the
     * two-way link choice in the cast panel.  The current tab is exposed so
     * the caller can move it when the preference changes elsewhere.
     */
    final class Segmented {
        final LinearLayout view;
        final TextView[] tabs;
        int selected;

        Segmented(LinearLayout view, TextView[] tabs) {
            this.view = view;
            this.tabs = tabs;
        }

        void setSelected(int index) {
            if (index < 0 || index >= tabs.length) {
                return;
            }
            selected = index;
            for (int i = 0; i < tabs.length; i++) {
                boolean on = i == index;
                tabs[i].setSelected(on);
                tabs[i].setTextColor(on ? ACCENT : DIM);
                tabs[i].setBackground(on ? ripple(SEG_ON, 6f, 0x24FFFFFF)
                        : ripple(0, 6f, 0x14FFFFFF));
            }
        }
    }

    Segmented segmented(String[] labels, int checked, final Pick pick) {
        LinearLayout box = new LinearLayout(ctx);
        box.setOrientation(LinearLayout.HORIZONTAL);
        box.setBackground(round(FIELD, 8f, LINE));
        box.setPadding(dp(2), dp(2), dp(2), dp(2));
        final TextView[] tabs = new TextView[labels.length];
        for (int i = 0; i < labels.length; i++) {
            TextView tab = new TextView(ctx);
            tab.setText(labels[i]);
            tab.setTextSize(TypedValue.COMPLEX_UNIT_SP, 12.5f);
            tab.setTypeface(MEDIUM);
            tab.setSingleLine(true);
            tab.setGravity(Gravity.CENTER);
            tab.setPadding(dp(6), dp(6), dp(6), dp(6));
            box.addView(tab, new LinearLayout.LayoutParams(
                    0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
            tabs[i] = tab;
        }
        final Segmented seg = new Segmented(box, tabs);
        seg.setSelected(checked);
        for (int i = 0; i < tabs.length; i++) {
            final int index = i;
            tabs[i].setOnClickListener(new View.OnClickListener() {
                @Override public void onClick(View v) {
                    if (seg.selected == index) {
                        return;
                    }
                    seg.setSelected(index);
                    if (pick != null) {
                        pick.onPick(index);
                    }
                }
            });
        }
        return seg;
    }

    /** A tiny pill label: state badges in lists ("投屏中", "已配对"). */
    TextView badge(String label, int fg, int bg) {
        TextView t = text(label, 10.5f, fg, true);
        t.setBackground(round(bg, 9f, 0));
        t.setPadding(dp(7), dp(2), dp(7), dp(3));
        t.setSingleLine(true);
        return t;
    }

    /** A quiet outline button: charcoal field, hairline edge, light text. */
    Button button(String label) {
        Button b = new Button(ctx);
        b.setText(label);
        b.setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f);
        b.setTextColor(TEXT);
        b.setTypeface(MEDIUM);
        b.setAllCaps(false);
        b.setGravity(Gravity.CENTER);
        b.setBackground(ripple(FIELD, 8f, LINE, 0x24FFFFFF));
        b.setPadding(dp(16), dp(9), dp(16), dp(9));
        b.setMinHeight(0);
        b.setMinimumHeight(0);
        b.setMinWidth(0);
        b.setMinimumWidth(0);
        b.setStateListAnimator(null);
        return b;
    }

    /** The compact outline button used inside list rows. */
    Button smallButton(String label) {
        Button b = button(label);
        b.setTextSize(TypedValue.COMPLEX_UNIT_SP, 12.5f);
        b.setPadding(dp(12), dp(6), dp(12), dp(6));
        return b;
    }

    /** The compact filled button: the one action of a list row ("连接"). */
    Button smallPrimaryButton(String label) {
        Button b = smallButton(label);
        b.setTextColor(ON_ACCENT);
        b.setBackground(ripple(BTN, 8f, 0x33000000));
        return b;
    }

    /** The one filled button of a screen: light fill, dark ink (host primary). */
    Button primaryButton(String label) {
        Button b = button(label);
        b.setTextColor(ON_ACCENT);
        b.setBackground(ripple(BTN, 8f, 0x33000000));
        b.setPadding(dp(18), dp(10), dp(18), dp(10));
        return b;
    }

    /** A flat accent text button for a secondary link. */
    Button textButton(String label) {
        Button b = button(label);
        b.setTextSize(TypedValue.COMPLEX_UNIT_SP, 12.5f);
        b.setTextColor(ACCENT);
        b.setBackground(ripple(0, 8f, 0x263FD1A5));
        b.setPadding(dp(10), dp(6), dp(10), dp(6));
        return b;
    }

    /** A 48dp touch target with a vector glyph and a borderless ripple. */
    ImageButton iconButton(int resId, int tint, String description) {
        return iconButton(resId, tint, description, 48);
    }

    ImageButton iconButton(int resId, int tint, String description, int sizeDp) {
        ImageButton b = new ImageButton(ctx);
        b.setImageResource(resId);
        b.setImageTintList(ColorStateList.valueOf(tint));
        b.setContentDescription(description);
        b.setScaleType(ImageView.ScaleType.FIT_CENTER);
        int pad = Math.max(dp(8), (dp(sizeDp) - dp(22)) / 2);
        b.setPadding(pad, pad, pad, pad);
        TypedValue tv = new TypedValue();
        if (ctx.getTheme().resolveAttribute(android.R.attr.selectableItemBackgroundBorderless, tv, true)) {
            b.setBackgroundResource(tv.resourceId);
        }
        b.setLayoutParams(new LinearLayout.LayoutParams(dp(sizeDp), dp(sizeDp)));
        return b;
    }

    /**
     * The floating tune button of the cast view, shaped like the real HUD's
     * gear: translucent charcoal disc, hairline edge, light glyph.
     */
    ImageButton circleIconButton(int resId, int tint, String description, int sizeDp,
                                 int fill, int stroke) {
        ImageButton b = new ImageButton(ctx);
        b.setImageResource(resId);
        b.setImageTintList(ColorStateList.valueOf(tint));
        b.setContentDescription(description);
        b.setScaleType(ImageView.ScaleType.FIT_CENTER);
        int pad = Math.max(dp(8), (dp(sizeDp) - dp(21)) / 2);
        b.setPadding(pad, pad, pad, pad);
        b.setBackground(ripple(fill, sizeDp / 2f, stroke, 0x33FFFFFF));
        b.setLayoutParams(new LinearLayout.LayoutParams(dp(sizeDp), dp(sizeDp)));
        return b;
    }

    /**
     * A text field in the host's field style: a dark rounded box with a
     * hairline border that brightens a little while it has focus.
     */
    EditText input(String hint, int inputType) {
        final EditText e = new EditText(ctx);
        e.setHint(hint);
        e.setHintTextColor(FAINT);
        e.setTextColor(TEXT);
        e.setTextSize(TypedValue.COMPLEX_UNIT_SP, 13.5f);
        e.setSingleLine(true);
        e.setInputType(inputType);
        e.setBackground(round(FIELD, 8f, LINE));
        e.setPadding(dp(12), dp(9), dp(12), dp(9));
        e.setMinHeight(0);
        e.setMinimumHeight(0);
        e.setOnFocusChangeListener(new View.OnFocusChangeListener() {
            @Override public void onFocusChange(View v, boolean hasFocus) {
                v.setBackground(round(FIELD, 8f, hasFocus ? FAINT : LINE));
            }
        });
        return e;
    }

    View divider() {
        View v = new View(ctx);
        v.setLayoutParams(new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, Math.max(1, dp(1))));
        v.setBackgroundColor(HAIR);
        return v;
    }

    View dot(int color) {
        View v = new View(ctx);
        GradientDrawable g = new GradientDrawable();
        g.setShape(GradientDrawable.OVAL);
        g.setColor(color);
        v.setBackground(g);
        return v;
    }

    // ------------------------------------------------------------------ HUD

    /**
     * Paints the formal HUD read-out into one TextView: a latency-tinted status
     * dot, then a medium sans-serif first line in light grey and smaller,
     * secondary-grey lines below it.  {@code lines} is exactly what
     * {@link #hudLines(Stats, String, boolean[])} returns: the first row is
     * the primary read-out (size / frame rate), the rest are supporting
     * read-outs (bitrate and latency, encoder).  No caption words are added
     * here or anywhere.
     */
    void hudReadout(TextView t, String[] lines, float headSp, float subSp, int dotColor) {
        if (lines == null || lines.length == 0) {
            t.setText("");
            return;
        }
        int head = Math.max(1, Math.round(headSp));
        int sub = Math.max(1, Math.round(subSp));
        SpannableStringBuilder sb = new SpannableStringBuilder();
        sb.append("● ");
        sb.append(lines[0]);
        int headEnd = sb.length();
        sb.setSpan(new TypefaceSpan("sans-serif-medium"), 0, headEnd, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
        sb.setSpan(new AbsoluteSizeSpan(head, true), 0, headEnd, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
        sb.setSpan(new ForegroundColorSpan(HUD_FG), 0, headEnd, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
        // The dot borrows the latency tint, like the drawn circle in HudView.
        sb.setSpan(new ForegroundColorSpan(dotColor), 0, 1, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
        for (int i = 1; i < lines.length; i++) {
            sb.append('\n');
            int s = sb.length();
            sb.append(lines[i]);
            int e = sb.length();
            sb.setSpan(new TypefaceSpan("sans-serif"), s, e, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
            sb.setSpan(new AbsoluteSizeSpan(sub, true), s, e, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
            sb.setSpan(new ForegroundColorSpan(HUD_DIM), s, e, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
        }
        t.setTypeface(REGULAR);
        t.setTextColor(HUD_DIM);
        t.setTextSize(TypedValue.COMPLEX_UNIT_SP, subSp);
        t.setLineSpacing(dp(2f), 1f);
        // A soft hard-shadow stand-in; the preview behind it is always dark,
        // so the read-out stays legible even where a device ignores it.
        t.setShadowLayer(Math.max(1f, dp(1.2f)), 0f, dp(0.7f), 0xDD000000);
        t.setText(sb);
    }

    /** True when at least one of the four read-out groups is switched on. */
    static boolean anyHudItem(boolean[] items) {
        if (items == null) {
            return false;
        }
        for (int i = 0; i < Prefs.HUD_ITEMS && i < items.length; i++) {
            if (items[i]) {
                return true;
            }
        }
        return false;
    }

    /**
     * The first read-out line, word for word what HudView.line1() draws.
     * Shared code would be nicer, but HudView is an overlay view and this
     * runs in a TextView preview; keeping the two format strings identical
     * (and tested by comparing them) is the next best thing.
     */
    static String hudFirstLine(Stats s) {
        String size = s.width > 0
                ? String.format(Locale.US, "%d × %d", s.width, s.height) : "—";
        double shown = s.shownFps > 0 ? s.shownFps : s.streamFps;
        if (shown > 0) {
            size += String.format(Locale.US, " · 显示 %.0f fps", shown);
        }
        if (s.streamFps > shown + 1.0) {
            size += String.format(Locale.US, "（收 %.0f）", s.streamFps);
        }
        if (s.screenHz > 0) {
            size += String.format(Locale.US, "（屏 %.0f Hz）", s.screenHz);
        }
        return size;
    }

    /** "6.25 Mbps · 6 ms" with whichever halves are enabled -- HudView.rateLine(). */
    static String hudRateLine(Stats s, boolean[] items) {
        String out = "";
        if (items[Prefs.HUD_BITRATE]) {
            out = s.mbps > 0 ? String.format(Locale.US, "%.2f Mbps", s.mbps) : "— Mbps";
        }
        if (items[Prefs.HUD_LATENCY] && s.latencyMs >= 0) {
            if (!out.isEmpty()) {
                out += " · ";
            }
            out += String.format(Locale.US, "%.0f ms", s.latencyMs);
        }
        return out;
    }

    /** The colour of the status dot in the real overlay. */
    static int hudDotColor(Stats s, boolean[] items) {
        if (s == null) {
            return FAINT;
        }
        if (items[Prefs.HUD_LATENCY]) {
            if (s.latencyMs < 0) {
                return DIM;
            }
            if (s.latencyMs <= 18) {
                return HUD_GOOD;
            }
            if (s.latencyMs <= 40) {
                return HUD_WARN;
            }
            return HUD_BAD;
        }
        return HUD_GOOD;
    }

    /**
     * The lines the formal HUD shows for a live snapshot, in the same order
     * and with the same separators as HudView.drawReadout().  Only the
     * groups that are ticked are produced; an unticked group leaves no hole.
     */
    static String[] hudLines(Stats s, String note, boolean[] items) {
        ArrayList<String> out = new ArrayList<String>();
        if (s == null) {
            return hudSkeleton(items);
        }
        if (items[Prefs.HUD_RESOLUTION]) {
            out.add(hudFirstLine(s));
        }
        String rates = hudRateLine(s, items);
        if (!rates.isEmpty()) {
            out.add(rates);
        }
        if (items[Prefs.HUD_ENCODER] && note != null && !note.isEmpty()) {
            out.add(note);
        }
        return out.toArray(new String[0]);
    }

    /**
     * The same shape of read-out with dashes where the numbers will go.  Used
     * before the first statistics report: it shows what the overlay will look
     * like without inventing a single value.
     */
    static String[] hudSkeleton(boolean[] items) {
        ArrayList<String> out = new ArrayList<String>();
        if (items[Prefs.HUD_RESOLUTION]) {
            out.add("— × — · 显示 — fps");
        }
        String rates = "";
        if (items[Prefs.HUD_BITRATE]) {
            rates = "— Mbps";
        }
        if (items[Prefs.HUD_LATENCY]) {
            if (!rates.isEmpty()) {
                rates += " · ";
            }
            rates += "— ms";
        }
        if (!rates.isEmpty()) {
            out.add(rates);
        }
        if (items[Prefs.HUD_ENCODER]) {
            out.add("—");
        }
        return out.toArray(new String[0]);
    }

    /** True while the snapshot has no live numbers and a skeleton is shown. */
    static boolean hudWaiting(boolean showHud, boolean[] items, boolean streaming, Stats s) {
        return showHud && anyHudItem(items) && !(streaming && s != null);
    }

    /**
     * One call that paints a HUD preview exactly as the overlay would look
     * right now: off -> "已关闭"; nothing ticked -> "未选择"; live stats ->
     * the real read-out; otherwise -> the dash skeleton.  The caller only
     * has to toggle its "waiting for data" footnote with {@link #hudWaiting}.
     */
    void hudSnapshot(TextView t, boolean showHud, boolean[] items,
                     boolean streaming, Stats s, String note, float headSp, float subSp) {
        if (!showHud) {
            hudPlaceholder(t, Lang.t("状态浮窗已关闭", "Status overlay is off"),
                    Math.max(12f, subSp));
            return;
        }
        if (!anyHudItem(items)) {
            hudPlaceholder(t, Lang.t("未选择要显示的项目", "Nothing selected to show"),
                    Math.max(12f, subSp));
            return;
        }
        boolean live = streaming && s != null;
        String[] lines = live ? hudLines(s, note, items) : hudSkeleton(items);
        if (lines.length == 0) {
            hudPlaceholder(t, Lang.t("未选择要显示的项目", "Nothing selected to show"),
                    Math.max(12f, subSp));
            return;
        }
        hudReadout(t, lines, headSp, subSp, live ? hudDotColor(s, items) : FAINT);
    }

    /** The placeholder shown instead of a read-out: HUD off or nothing picked. */
    void hudPlaceholder(TextView t, String s, float sp) {
        t.setShadowLayer(0f, 0f, 0f, 0x00000000);
        t.setTypeface(REGULAR);
        t.setTextSize(TypedValue.COMPLEX_UNIT_SP, sp);
        t.setTextColor(FAINT);
        t.setLineSpacing(0f, 1f);
        t.setText(s);
    }

    void toast(String msg) {
        Toast.makeText(ctx, msg, Toast.LENGTH_SHORT).show();
    }
}
