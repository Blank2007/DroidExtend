package com.droidextend;

import android.content.Context;
import android.content.res.ColorStateList;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.Button;
import android.widget.CheckBox;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.TextView;
import android.widget.Toast;

/**
 * Drawing helpers shared by the phone-side interface shells (the detailed
 * settings page and the in-casting settings panel).
 *
 * <p>They paint with the same greys and pill shapes as the sheet in
 * MainActivity so the new screens look like they belong to the same app.  No
 * method here reads or writes a setting: the shells only show the layout.
 */
final class ShellUi {

    interface Pick {
        void onPick(int index);
    }

    static final int BG = 0xFF0E0F12;
    static final int CARD = 0xFF141519;
    static final int FIELD = 0xFF0F1013;
    static final int LINE = 0xFF2A2C31;
    static final int TEXT = 0xFFECECEC;
    static final int DIM = 0xFF9EA1AA;
    static final int FAINT = 0xFF6E7178;
    static final int GREEN = 0xFF3FD1A5;
    static final int GREEN_BG = 0xFF12261F;
    static final int CHIP = 0xFF1B1D22;
    static final int ACCENT = 0xFFECECEC;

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
        TextView t = text(s, 12f, DIM, false);
        t.setLineSpacing(dp(2), 1f);
        return t;
    }

    /** The small dim heading that sits above a group or a segmented row. */
    TextView segTitle(String s) {
        TextView t = text(s, 12.5f, DIM, true);
        t.setPadding(0, dp(12), 0, dp(6));
        return t;
    }

    /** A rounded card holding a group of rows. */
    LinearLayout card() {
        LinearLayout c = new LinearLayout(ctx);
        c.setOrientation(LinearLayout.VERTICAL);
        c.setBackground(round(CARD, 12f, LINE));
        c.setPadding(dp(14), dp(8), dp(14), dp(12));
        return c;
    }

    /** label on the left, value on the right (e.g. "语言   简体中文 ›"). */
    LinearLayout valueRow(String label, String value, View.OnClickListener onClick) {
        LinearLayout row = new LinearLayout(ctx);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setPadding(0, dp(11), 0, dp(11));
        row.setMinimumHeight(dp(44));
        TextView k = text(label, 14.5f, TEXT, false);
        row.addView(k, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        TextView v = text(value, 13f, DIM, false);
        v.setGravity(Gravity.END);
        row.addView(v);
        if (onClick != null) {
            row.setOnClickListener(onClick);
            row.setClickable(true);
        }
        return row;
    }

    CheckBox checkRow(String label, boolean on) {
        CheckBox cb = new CheckBox(ctx);
        cb.setText(label);
        cb.setTextSize(TypedValue.COMPLEX_UNIT_SP, 14.5f);
        cb.setTextColor(TEXT);
        cb.setChecked(on);
        cb.setButtonTintList(ColorStateList.valueOf(0xFFB9BCC2));
        cb.setPadding(0, dp(7), 0, dp(7));
        return cb;
    }

    /**
     * A segmented control: every choice in one rounded row, the picked one
     * filled with the accent colour (the same shape the main sheet uses).
     */
    LinearLayout segment(String[] labels, int checked, final Pick pick) {
        final LinearLayout row = new LinearLayout(ctx);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setBackground(round(FIELD, 10f, LINE));
        int pad = dp(3);
        row.setPadding(pad, pad, pad, pad);
        final TextView[] cells = new TextView[labels.length];
        final int[] at = {Math.max(0, Math.min(labels.length - 1, checked))};
        for (int i = 0; i < labels.length; i++) {
            final int idx = i;
            TextView cell = text(labels[i], 13.5f, DIM, false);
            cell.setGravity(Gravity.CENTER);
            cell.setSingleLine(true);
            cell.setPadding(dp(4), dp(9), dp(4), dp(9));
            cell.setLayoutParams(new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
            cell.setOnClickListener(new View.OnClickListener() {
                @Override public void onClick(View v) {
                    if (at[0] == idx) {
                        return;
                    }
                    at[0] = idx;
                    paintSegments(cells, idx);
                    if (pick != null) {
                        pick.onPick(idx);
                    }
                }
            });
            cells[i] = cell;
            row.addView(cell);
        }
        paintSegments(cells, at[0]);
        return row;
    }

    void paintSegments(TextView[] cells, int checked) {
        for (int i = 0; i < cells.length; i++) {
            boolean on = i == checked;
            cells[i].setBackground(round(on ? ACCENT : 0x00000000, 8f, 0));
            cells[i].setTextColor(on ? BG : DIM);
            cells[i].setTypeface(Typeface.create(on ? "sans-serif-medium" : "sans-serif", Typeface.NORMAL));
        }
    }

    /** Secondary pill button ("清空日志" shape). */
    Button button(String label) {
        Button b = new Button(ctx);
        b.setText(label);
        b.setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f);
        b.setTextColor(TEXT);
        b.setAllCaps(false);
        b.setBackground(round(0x14FFFFFF, 9f, 0x2BFFFFFF));
        b.setPadding(dp(16), dp(9), dp(16), dp(9));
        b.setMinimumHeight(0);
        b.setMinimumWidth(0);
        b.setStateListAnimator(null);
        return b;
    }

    /** The filled button used for the one main action on a panel. */
    Button primaryButton(String label) {
        Button b = button(label);
        b.setTextColor(BG);
        b.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        b.setBackground(round(ACCENT, 9f, 0));
        return b;
    }

    EditText input(String hint, int inputType) {
        EditText e = new EditText(ctx);
        e.setHint(hint);
        e.setHintTextColor(FAINT);
        e.setTextColor(TEXT);
        e.setTextSize(TypedValue.COMPLEX_UNIT_SP, 14f);
        e.setBackground(round(FIELD, 9f, LINE));
        e.setPadding(dp(12), dp(10), dp(12), dp(10));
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
