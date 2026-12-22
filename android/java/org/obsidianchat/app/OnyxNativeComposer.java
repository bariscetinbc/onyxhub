package org.obsidianchat.app;

import android.app.Activity;
import android.app.Dialog;
import android.content.Context;
import android.graphics.Color;
import android.graphics.PixelFormat;
import android.graphics.drawable.ColorDrawable;
import android.graphics.drawable.Drawable;
import android.os.Build;
import android.text.Editable;
import android.text.InputType;
import android.text.Layout;
import android.text.TextWatcher;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.KeyEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.Window;
import android.view.WindowInsets;
import android.view.WindowManager;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputMethodManager;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.TextView;
import java.lang.ref.WeakReference;

public final class OnyxNativeComposer {
    public static native void nativeOnComposerText(long chatId, long editSeq, String text, int heightPx);
    public static native void nativeOnComposerSend(long chatId);
    public static native void nativeOnComposerWindowFocus(boolean focused);

    private static OnyxComposerDialog dialog;
    private static WeakReference<Activity> ownerRef;
    private static EditText editText;
    private static View focusSink;

    private static long currentChatId = 0L;
    private static long editSeq = 0L;
    private static int lastX = Integer.MIN_VALUE;
    private static int lastY = Integer.MIN_VALUE;
    private static int lastW = Integer.MIN_VALUE;
    private static int lastH = Integer.MIN_VALUE;
    private static int lastTextArgb = 0;
    private static int lastHintArgb = 0;
    private static int lastAccentArgb = 0;
    private static float lastFontSizePx = -1.0f;
    private static String lastHint = null;
    private static boolean currentEnterToSend = true;
    private static int lastFocusRequestGen = 0;
    private static int lastReportedHeightPx = 0;
    private static boolean suppressWatcher = false;

    private OnyxNativeComposer() {
    }

    private static final class OnyxComposerDialog extends Dialog {
        private final WeakReference<Activity> actRef;

        OnyxComposerDialog(Activity activity) {
            super(activity, android.R.style.Theme_DeviceDefault_Dialog);
            this.actRef = new WeakReference<Activity>(activity);
        }

        @Override
        public void onWindowFocusChanged(boolean hasFocus) {
            super.onWindowFocusChanged(hasFocus);
            try {
                nativeOnComposerWindowFocus(hasFocus);
            } catch (Throwable ignored) {
            }
        }

        @Override
        @SuppressWarnings("deprecation")
        public void onBackPressed() {
            if (focusSink != null) {
                focusSink.requestFocus();
            }
            Activity act = actRef.get();
            if (act != null && !act.isFinishing()) {
                boolean destroyed = Build.VERSION.SDK_INT >= 17 && act.isDestroyed();
                if (!destroyed) {
                    act.onBackPressed();
                    return;
                }
            }
            super.onBackPressed();
        }
    }

    private static int dp(Context ctx, float dpVal) {
        if (ctx == null) {
            return Math.round(dpVal);
        }
        return Math.round(dpVal * ctx.getResources().getDisplayMetrics().density);
    }

    private static boolean ensureDialog(final Activity activity) {
        if (activity == null || activity.isFinishing()) {
            return false;
        }
        if (Build.VERSION.SDK_INT >= 17 && activity.isDestroyed()) {
            return false;
        }
        Activity existingOwner = ownerRef != null ? ownerRef.get() : null;
        if (dialog != null && existingOwner == activity) {
            return true;
        }
        destroy();
        try {
            OnyxComposerDialog d = new OnyxComposerDialog(activity);
            Window w = d.getWindow();
            if (w == null) {
                return false;
            }
            w.requestFeature(Window.FEATURE_NO_TITLE);
            w.setBackgroundDrawable(new ColorDrawable(Color.TRANSPARENT));
            w.clearFlags(WindowManager.LayoutParams.FLAG_DIM_BEHIND);
            w.setDimAmount(0.0f);
            w.addFlags(
                WindowManager.LayoutParams.FLAG_NOT_TOUCH_MODAL
                    | WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN
                    | WindowManager.LayoutParams.FLAG_LAYOUT_NO_LIMITS
                    | WindowManager.LayoutParams.FLAG_HARDWARE_ACCELERATED
            );
            w.setSoftInputMode(
                WindowManager.LayoutParams.SOFT_INPUT_STATE_UNCHANGED
                    | WindowManager.LayoutParams.SOFT_INPUT_ADJUST_NOTHING
            );
            d.setCancelable(false);
            d.setCanceledOnTouchOutside(false);

            final FrameLayout root = new FrameLayout(activity);
            root.setBackgroundColor(Color.TRANSPARENT);

            final View sink = new View(activity);
            sink.setFocusable(true);
            sink.setFocusableInTouchMode(true);
            root.addView(sink, new FrameLayout.LayoutParams(0, 0));

            final EditText et = new EditText(activity);
            et.setBackground(null);
            et.setBackgroundColor(Color.TRANSPARENT);
            et.setSingleLine(false);
            et.setMaxLines(6);
            et.setHorizontallyScrolling(false);
            et.setVerticalScrollBarEnabled(true);
            et.setGravity(Gravity.CENTER_VERTICAL | Gravity.START);
            et.setIncludeFontPadding(false);
            int padH = dp(activity, 4.0f);
            int padV = dp(activity, 6.0f);
            et.setPadding(padH, padV, padH, padV);
            et.setInputType(
                InputType.TYPE_CLASS_TEXT
                    | InputType.TYPE_TEXT_FLAG_MULTI_LINE
                    | InputType.TYPE_TEXT_FLAG_CAP_SENTENCES
                    | InputType.TYPE_TEXT_FLAG_AUTO_CORRECT
            );
            et.setImeOptions(
                EditorInfo.IME_FLAG_NO_EXTRACT_UI
                    | EditorInfo.IME_FLAG_NO_FULLSCREEN
                    | EditorInfo.IME_ACTION_SEND
            );

            et.setOnEditorActionListener(new TextView.OnEditorActionListener() {
                @Override
                public boolean onEditorAction(TextView v, int actionId, KeyEvent event) {
                    if (currentEnterToSend && actionId == EditorInfo.IME_ACTION_SEND) {
                        try {
                            nativeOnComposerSend(currentChatId);
                        } catch (Throwable ignored) {
                        }
                        return true;
                    }
                    return false;
                }
            });

            et.setOnFocusChangeListener(new View.OnFocusChangeListener() {
                @Override
                public void onFocusChange(View v, boolean hasFocus) {
                    // Insets are driven by real WindowInsets callbacks rather than focus guesses.
                }
            });

            et.setOnKeyListener(new View.OnKeyListener() {
                @Override
                public boolean onKey(View v, int keyCode, KeyEvent event) {
                    if (!currentEnterToSend || event == null) {
                        return false;
                    }
                    if ((keyCode == KeyEvent.KEYCODE_ENTER || keyCode == KeyEvent.KEYCODE_NUMPAD_ENTER)
                        && !event.isShiftPressed()) {
                        if (event.getAction() == KeyEvent.ACTION_DOWN) {
                            try {
                                nativeOnComposerSend(currentChatId);
                            } catch (Throwable ignored) {
                            }
                            return true;
                        }
                        if (event.getAction() == KeyEvent.ACTION_UP) {
                            return true;
                        }
                    }
                    return false;
                }
            });

            et.addTextChangedListener(new TextWatcher() {
                @Override
                public void beforeTextChanged(CharSequence s, int start, int count, int after) {
                }

                @Override
                public void onTextChanged(CharSequence s, int start, int before, int count) {
                }

                @Override
                public void afterTextChanged(Editable s) {
                    if (suppressWatcher) {
                        return;
                    }
                    editSeq += 1L;
                    final long seqSnapshot = editSeq;
                    final long chatSnapshot = currentChatId;
                    final String value = s != null ? s.toString() : "";
                    int hPx = measureDesiredHeightPx();
                    lastReportedHeightPx = hPx;
                    try {
                        nativeOnComposerText(chatSnapshot, seqSnapshot, value, hPx);
                    } catch (Throwable ignored) {
                    }
                    et.post(new Runnable() {
                        @Override
                        public void run() {
                            if (editText != et || currentChatId != chatSnapshot || editSeq != seqSnapshot) {
                                return;
                            }
                            int postH = measureDesiredHeightPx();
                            if (postH != lastReportedHeightPx) {
                                lastReportedHeightPx = postH;
                                try {
                                    nativeOnComposerText(chatSnapshot, seqSnapshot, value, postH);
                                } catch (Throwable ignored) {
                                }
                            }
                        }
                    });
                }
            });

            root.addView(
                et,
                new FrameLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT,
                    ViewGroup.LayoutParams.MATCH_PARENT
                )
            );
            d.setContentView(root);
            w.getDecorView().setPadding(0, 0, 0, 0);

            if (Build.VERSION.SDK_INT >= 21) {
                w.getDecorView().setOnApplyWindowInsetsListener(new View.OnApplyWindowInsetsListener() {
                    @Override
                    public WindowInsets onApplyWindowInsets(View v, WindowInsets insets) {
                        boolean imeVisible = false;
                        if (Build.VERSION.SDK_INT >= 30 && insets != null) {
                            imeVisible = insets.isVisible(WindowInsets.Type.ime());
                        } else if (insets != null) {
                            imeVisible = insets.getSystemWindowInsetBottom() > dp(v.getContext(), 110.0f);
                        }
                        try {
                            OnyxImeView.nativeOnInsetsChanged(imeVisible);
                        } catch (Throwable ignored) {
                        }
                        if (insets == null) {
                            return null;
                        }
                        if (Build.VERSION.SDK_INT >= 30) {
                            return WindowInsets.CONSUMED;
                        }
                        @SuppressWarnings("deprecation")
                        WindowInsets consumed = insets.consumeSystemWindowInsets();
                        return consumed;
                    }
                });
            }

            dialog = d;
            ownerRef = new WeakReference<Activity>(activity);
            editText = et;
            focusSink = sink;
            lastX = Integer.MIN_VALUE;
            lastY = Integer.MIN_VALUE;
            lastW = Integer.MIN_VALUE;
            lastH = Integer.MIN_VALUE;
            lastTextArgb = 0;
            lastHintArgb = 0;
            lastAccentArgb = 0;
            lastFontSizePx = -1.0f;
            lastHint = null;
            return true;
        } catch (Throwable ignored) {
            destroy();
            return false;
        }
    }

    private static int measureDesiredHeightPx() {
        EditText et = editText;
        Context ctx = et != null ? et.getContext() : null;
        int minH = dp(ctx, 38.0f);
        int maxH = dp(ctx, 112.0f);
        if (et == null || et.length() == 0) {
            return minH;
        }
        Layout layout = et.getLayout();
        if (layout != null) {
            int contentH = layout.getHeight() + et.getTotalPaddingTop() + et.getTotalPaddingBottom();
            return Math.max(minH, Math.min(contentH, maxH));
        }
        return minH;
    }

    private static void applyAccentTint(EditText et, int accentArgb) {
        if (et == null) {
            return;
        }
        int highlight = (0x58 << 24) | (accentArgb & 0x00FFFFFF);
        et.setHighlightColor(highlight);
        if (Build.VERSION.SDK_INT >= 29) {
            try {
                Drawable cursor = et.getTextCursorDrawable();
                if (cursor != null) {
                    cursor.mutate();
                    cursor.setTint(accentArgb);
                    et.setTextCursorDrawable(cursor);
                }
                Drawable center = et.getTextSelectHandle();
                if (center != null) {
                    center.mutate();
                    center.setTint(accentArgb);
                    et.setTextSelectHandle(center);
                }
                Drawable left = et.getTextSelectHandleLeft();
                if (left != null) {
                    left.mutate();
                    left.setTint(accentArgb);
                    et.setTextSelectHandleLeft(left);
                }
                Drawable right = et.getTextSelectHandleRight();
                if (right != null) {
                    right.mutate();
                    right.setTint(accentArgb);
                    et.setTextSelectHandleRight(right);
                }
            } catch (Throwable ignored) {
            }
        }
    }

    private static void applyWindowBounds(Dialog d, int x, int y, int w, int h) {
        if (d == null) {
            return;
        }
        Window win = d.getWindow();
        if (win == null) {
            return;
        }
        WindowManager.LayoutParams lp = win.getAttributes();
        lp.gravity = Gravity.TOP | Gravity.START;
        lp.x = x;
        lp.y = y;
        lp.width = w;
        lp.height = h;
        lp.format = PixelFormat.TRANSLUCENT;
        lp.windowAnimations = 0;
        if (Build.VERSION.SDK_INT >= 28) {
            lp.layoutInDisplayCutoutMode =
                WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES;
        }
        try {
            win.setAttributes(lp);
        } catch (Throwable ignored) {
        }
    }

    public static void sync(
        final Activity activity,
        final long chatId,
        int x,
        int y,
        int w,
        int h,
        String hint,
        float fontSizePx,
        int textArgb,
        int hintArgb,
        int accentArgb,
        boolean enterToSend,
        boolean pushText,
        String draftText,
        long expectedEditSeq,
        int focusRequestGen
    ) {
        if (!ensureDialog(activity) || dialog == null || editText == null || focusSink == null) {
            return;
        }
        currentEnterToSend = enterToSend;

        if (lastTextArgb != textArgb) {
            lastTextArgb = textArgb;
            editText.setTextColor(textArgb);
        }
        if (lastHintArgb != hintArgb) {
            lastHintArgb = hintArgb;
            editText.setHintTextColor(hintArgb);
        }
        if (lastAccentArgb != accentArgb) {
            lastAccentArgb = accentArgb;
            applyAccentTint(editText, accentArgb);
        }
        if (Math.abs(lastFontSizePx - fontSizePx) > 0.25f) {
            lastFontSizePx = fontSizePx;
            editText.setTextSize(TypedValue.COMPLEX_UNIT_PX, Math.max(12.0f, fontSizePx));
        }
        String safeHint = hint != null ? hint : "";
        if (!safeHint.equals(lastHint)) {
            lastHint = safeHint;
            editText.setHint(safeHint);
        }

        int safeW = Math.max(1, w);
        int safeH = Math.max(1, h);
        boolean wasShowing = dialog.isShowing();
        boolean boundsChanged = !wasShowing || lastX != x || lastY != y || lastW != safeW || lastH != safeH;
        if (boundsChanged) {
            lastX = x;
            lastY = y;
            lastW = safeW;
            lastH = safeH;
            applyWindowBounds(dialog, x, y, safeW, safeH);
        }

        boolean chatChanged = (currentChatId != chatId);
        currentChatId = chatId;
        String safeDraft = draftText != null ? draftText : "";
        if (chatChanged || (pushText && editSeq == expectedEditSeq)) {
            Editable current = editText.getText();
            String currentStr = current != null ? current.toString() : "";
            if (!safeDraft.equals(currentStr)) {
                suppressWatcher = true;
                try {
                    editText.setText(safeDraft);
                    editText.setSelection(editText.length());
                } finally {
                    suppressWatcher = false;
                }
            }
            if (chatChanged) {
                editSeq = 0L;
                lastReportedHeightPx = 0;
            }
            final EditText etRef = editText;
            final long chatSnapshot = currentChatId;
            final long seqSnapshot = editSeq;
            final String textSnapshot = safeDraft;
            etRef.post(new Runnable() {
                @Override
                public void run() {
                    if (editText != etRef || currentChatId != chatSnapshot) {
                        return;
                    }
                    int measured = measureDesiredHeightPx();
                    if (measured != lastReportedHeightPx) {
                        lastReportedHeightPx = measured;
                        try {
                            nativeOnComposerText(chatSnapshot, seqSnapshot, textSnapshot, measured);
                        } catch (Throwable ignored) {
                        }
                    }
                }
            });
        }

        boolean wantsFocus = (focusRequestGen != lastFocusRequestGen);
        lastFocusRequestGen = focusRequestGen;

        if (!wasShowing) {
            if (!OnyxMainActivity.isForeground()) {
                return;
            }
            View decor = activity.getWindow() != null ? activity.getWindow().getDecorView() : null;
            if (decor == null || decor.getWindowToken() == null) {
                return;
            }
            if (!wantsFocus) {
                focusSink.requestFocus();
            }
            try {
                dialog.show();
            } catch (Throwable ignored) {
                return;
            }
            applyWindowBounds(dialog, x, y, safeW, safeH);
        }

        if (wantsFocus) {
            editText.requestFocus();
            editText.setSelection(editText.length());
            InputMethodManager imm =
                (InputMethodManager) activity.getSystemService(Context.INPUT_METHOD_SERVICE);
            if (imm != null) {
                imm.showSoftInput(editText, InputMethodManager.SHOW_IMPLICIT);
            }
        }
    }

    private static void clearDialogFields(boolean resetFocusGen) {
        boolean hadDialog = (dialog != null);
        if (dialog != null) {
            try {
                dialog.dismiss();
            } catch (Throwable ignored) {
            }
        }
        dialog = null;
        ownerRef = null;
        editText = null;
        focusSink = null;
        currentChatId = 0L;
        editSeq = 0L;
        lastX = Integer.MIN_VALUE;
        lastY = Integer.MIN_VALUE;
        lastW = Integer.MIN_VALUE;
        lastH = Integer.MIN_VALUE;
        lastTextArgb = 0;
        lastHintArgb = 0;
        lastAccentArgb = 0;
        lastFontSizePx = -1.0f;
        lastHint = null;
        lastReportedHeightPx = 0;
        suppressWatcher = false;
        if (resetFocusGen) {
            currentEnterToSend = true;
            lastFocusRequestGen = 0;
        }
        if (hadDialog) {
            try {
                nativeOnComposerWindowFocus(false);
            } catch (Throwable ignored) {
            }
        }
    }

    public static void hide(Activity activity, boolean hideKeyboard) {
        if (dialog != null && dialog.isShowing()) {
            if (hideKeyboard && editText != null && editText.getWindowToken() != null && activity != null) {
                try {
                    InputMethodManager imm =
                        (InputMethodManager) activity.getSystemService(Context.INPUT_METHOD_SERVICE);
                    if (imm != null) {
                        imm.hideSoftInputFromWindow(editText.getWindowToken(), 0);
                    }
                } catch (Throwable ignored) {
                }
            }
            if (focusSink != null) {
                focusSink.requestFocus();
            }
        }
        clearDialogFields(false);
    }

    public static void destroy() {
        clearDialogFields(true);
    }
}
