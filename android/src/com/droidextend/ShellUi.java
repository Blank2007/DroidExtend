package com.droidextend;

import android.content.Context;
import android.content.res.ColorStateList;
import android.graphics.Typeface;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.RippleDrawable;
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

/**
 * Building blocks for the phone-side interface shells, in the platform
 * Material Design look (dark surface, teal accent, native check boxes, radio
 * buttons, text fields and ripples).
 *
 * <p>No method here reads or writes a setting: the shells only paint the
 * layout.  {@link ShellState} carries the one piece of in-memory review state
 * (which read-outs the HUD may show).
 */
final class ShellUi {

    interface Pick {
        void onPick(int index);
    }

    // Material Design dark palette — the same tokens as res/values/colors.xml.
    static final int BG = 0xFF121212;
    static final int SURFACE = 0xFF1E1E1E;
    static final int SURFACE_HI = 0xFF2C2C2C;
    static final int LINE = 0xFF343434;
    static final int TEXT = 0xFFE6E6E6;
    static final int DIM = 0xFFADADAD;
    static final int FAINT = 0xFF8A8A8A;
    static final int ACCENT = 0xFF80CBC4;
    static final int ON_ACCENT = 0xFF003731;
    static final int ERROR = 0xFFCF6679;
    static final int HUD_BG = 0xFF0C0E10;
    static final int HUD_FG = 0xFFD6DEE8;

    final Context ctx;

    ShellUi(Context ctx) {
        this.ctx = ctx;
    }

    int dp(float v) {
        return Math.round(v * ctx.getResources().getDisplayMetrics().density);
    }

    /** A rounded rectangle used as a background.  No stroke when strokeColor is 0. */
    GradientDrawable round(int fill, float radiusDp, int strokeColor) {
        GradientDrawable g = new GradientDrawable();
        g.setColor(fill);
        g.setCornerRadius(dp(radiusDp));
        if (strokeColor != 0) {
            g.setStroke(Math.max(1, dp(1)), strokeColor);
        }
        return g;
    }

    /** A rounded Material surface that answers a press with a ripple. */
    Drawable ripple(int fill, float radiusDp, int rippleColor) {
        GradientDrawable content = round(fill, radiusDp, 0);
        GradientDrawable mask = round(0xFFFFFFFF, radiusDp, 0);
        return new RippleDrawable(ColorStateList.valueOf(rippleColor), content, mask);
    }

    TextView text(CharSequence s, float sp, int color, boolean medium) {
        TextView t = new TextView(ctx);
        t.setText(s);
        t.setTextSize(TypedValue.COMPLEX_UNIT_SP, sp);
        t.setTextColor(color);
        if (medium) {
            t.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        }
        return t;
    }

    TextView hint(String s) {
        TextView t = text(s, 13f, DIM, false);
        t.setLineSpacing(0, 1.15f);
        return t;
    }

    /** The small accent heading that sits above a sub-group ("屏幕方向"). */
    TextView segTitle(String s) {
        TextView t = text(s, 12.5f, ACCENT, true);
        t.setPadding(0, dp(14), 0, dp(6));
        return t;
    }

    /** A rounded surface holding a group of rows. */
    LinearLayout card() {
        LinearLayout c = new LinearLayout(ctx);
        c.setOrientation(LinearLayout.VERTICAL);
        c.setBackground(round(SURFACE, 16f, 0));
        c.setPadding(dp(16), dp(4), dp(16), dp(8));
        return c;
    }

    /** label on the left, value (and a chevron when it opens something) on the right. */
    LinearLayout valueRow(String label, String value, View.OnClickListener onClick) {
        LinearLayout row = new LinearLayout(ctx);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setPadding(0, dp(12), 0, dp(12));
        row.setMinimumHeight(dp(48));
        TextView k = text(label, 15f, TEXT, false);
        row.addView(k, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        TextView v = text(value, 13f, DIM, false);
        v.setGravity(Gravity.END);
        row.addView(v);
        if (onClick != null) {
            row.setBackground(ripple(0, 12f, 0x26FFFFFF));
            row.setOnClickListener(onClick);
            row.setClickable(true);
            ImageView chev = new ImageView(ctx);
            chev.setImageResource(R.drawable.ic_chevron_right);
            chev.setImageTintList(ColorStateList.valueOf(FAINT));
            LinearLayout.LayoutParams cl = new LinearLayout.LayoutParams(dp(18), dp(18));
            cl.leftMargin = dp(2);
            row.addView(chev, cl);
        }
        return row;
    }

    /** A native Material check box: teal tick, the same on every shell screen. */
    CheckBox checkRow(String label, boolean on) {
        CheckBox cb = new CheckBox(ctx);
        cb.setText(label);
        cb.setTextSize(TypedValue.COMPLEX_UNIT_SP, 15f);
        cb.setTextColor(TEXT);
        cb.setChecked(on);
        cb.setButtonTintList(ColorStateList.valueOf(ACCENT));
        cb.setGravity(Gravity.CENTER_VERTICAL);
        cb.setMinHeight(dp(44));
        cb.setPadding(0, 0, 0, 0);
        return cb;
    }

    /**
     * A Material radio row: single choice within a line, drawn with the native
     * RadioButton in the tinted accent colour.  The returned view is the group.
     */
    LinearLayout radioRow(String[] labels, int checked, final Pick pick) {
        final RadioGroup group = new RadioGroup(ctx);
        group.setOrientation(RadioGroup.HORIZONTAL);
        final RadioButton[] buttons = new RadioButton[labels.length];
        for (int i = 0; i < labels.length; i++) {
            RadioButton rb = new RadioButton(ctx);
            rb.setId(View.generateViewId());
            rb.setText(labels[i]);
            rb.setTextSize(TypedValue.COMPLEX_UNIT_SP, 14.5f);
            rb.setTextColor(TEXT);
            rb.setButtonTintList(ColorStateList.valueOf(ACCENT));
            rb.setSingleLine(true);
            rb.setPadding(0, 0, 0, 0);
            group.addView(rb, new RadioGroup.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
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

    /** A tonal Material button: teal text on a translucent teal surface. */
    Button button(String label) {
        Button b = new Button(ctx);
        b.setText(label);
        b.setTextSize(TypedValue.COMPLEX_UNIT_SP, 14f);
        b.setTextColor(ACCENT);
        b.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        b.setAllCaps(false);
        b.setBackground(ripple(0x1F80CBC4, 22f, 0x3380CBC4));
        b.setPadding(dp(18), dp(10), dp(18), dp(10));
        b.setMinHeight(0);
        b.setMinimumHeight(0);
        b.setMinWidth(0);
        b.setMinimumWidth(0);
        b.setStateListAnimator(null);
        return b;
    }

    /** The filled accent button used for the one main action on a panel. */
    Button primaryButton(String label) {
        Button b = button(label);
        b.setTextColor(ON_ACCENT);
        b.setBackground(ripple(ACCENT, 22f, 0x66FFFFFF));
        return b;
    }

    /** A flat text button for a secondary link. */
    Button textButton(String label) {
        Button b = button(label);
        b.setBackground(ripple(0, 18f, 0x3380CBC4));
        b.setPadding(dp(10), dp(8), dp(10), dp(8));
        return b;
    }

    /** A 48dp touch target with a vector glyph and a borderless ripple. */
    ImageButton iconButton(int resId, int tint, String description) {
        ImageButton b = new ImageButton(ctx);
        b.setImageResource(resId);
        b.setImageTintList(ColorStateList.valueOf(tint));
        b.setContentDescription(description);
        b.setScaleType(ImageView.ScaleType.FIT_CENTER);
        b.setPadding(dp(12), dp(12), dp(12), dp(12));
        TypedValue tv = new TypedValue();
        if (ctx.getTheme().resolveAttribute(android.R.attr.selectableItemBackgroundBorderless, tv, true)) {
            b.setBackgroundResource(tv.resourceId);
        }
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(dp(48), dp(48));
        b.setLayoutParams(lp);
        return b;
    }

    /**
     * A text field in the platform Material style (the theme's own underline
     * field, accent colour on focus).
     */
    EditText input(String hint, int inputType) {
        EditText e = new EditText(ctx);
        e.setHint(hint);
        e.setHintTextColor(FAINT);
        e.setTextColor(TEXT);
        e.setTextSize(TypedValue.COMPLEX_UNIT_SP, 15f);
        e.setSingleLine(true);
        e.setInputType(inputType);
        return e;
    }

    View divider() {
        View v = new View(ctx);
        v.setLayoutParams(new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, Math.max(1, dp(1))));
        v.setBackgroundColor(LINE);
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

    void toast(String msg) {
        Toast.makeText(ctx, msg, Toast.LENGTH_SHORT).show();
    }
}
