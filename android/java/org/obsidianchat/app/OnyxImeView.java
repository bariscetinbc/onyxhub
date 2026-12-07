package org.obsidianchat.app;

import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;
import android.os.Build;
import android.text.Editable;
import android.text.InputType;
import android.text.Selection;
import android.text.SpannableStringBuilder;
import android.view.KeyCharacterMap;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.View;
import android.view.WindowInsets;
import android.view.inputmethod.BaseInputConnection;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.ExtractedText;
import android.view.inputmethod.ExtractedTextRequest;
import android.view.inputmethod.InputConnection;
import android.view.inputmethod.InputMethodManager;

public final class OnyxImeView extends View {
    public static final int KIND_PREEDIT = 1;
    public static final int KIND_COMMIT = 2;
    public static final int KIND_DELETE_SURROUNDING = 3;
    public static final int KIND_KEY = 4;
    public static final int KIND_SELECTION = 5;
    public static final int KIND_ACTION = 6;

    public static final int ACTION_SELECT_ALL = 1;
    public static final int ACTION_COPY = 2;
    public static final int ACTION_CUT = 3;
    public static final int ACTION_PASTE = 4;

    public static final int MOD_SHIFT = 1;
    public static final int MOD_CTRL = 2;
    public static final int MOD_ALT = 4;

    public static final int KEY_BACKSPACE = 1;
    public static final int KEY_DELETE = 2;
    public static final int KEY_ENTER = 3;
    public static final int KEY_TAB = 4;
    public static final int KEY_ARROW_LEFT = 5;
    public static final int KEY_ARROW_RIGHT = 6;
    public static final int KEY_ARROW_UP = 7;
    public static final int KEY_ARROW_DOWN = 8;
    public static final int KEY_HOME = 9;
    public static final int KEY_END = 10;

    final SpannableStringBuilder editable = new SpannableStringBuilder();
    private OnyxInputConnection activeConnection;

    public static native void nativeOnImeEvent(int kind, int arg1, int arg2, String text);
    public static native void nativeOnInsetsChanged(boolean imeVisible);

    public static void installInsetsWatcher(View rootView) {
        if (rootView == null || Build.VERSION.SDK_INT < 21) {
            return;
        }
        rootView.setOnApplyWindowInsetsListener(new View.OnApplyWindowInsetsListener() {
            @Override
            public WindowInsets onApplyWindowInsets(View v, WindowInsets insets) {
                boolean imeVisible = false;
                if (Build.VERSION.SDK_INT >= 30 && insets != null) {
                    imeVisible = insets.isVisible(WindowInsets.Type.ime());
                } else if (insets != null) {
                    imeVisible = insets.getSystemWindowInsetBottom() > (int) (v.getResources().getDisplayMetrics().density * 110.0f);
                }
                try {
                    nativeOnInsetsChanged(imeVisible);
                } catch (Throwable ignored) {
                }
                return v.onApplyWindowInsets(insets);
            }
        });
    }

    private static void dispatch(int kind, int arg1, int arg2, String text) {
        try {
            nativeOnImeEvent(kind, arg1, arg2, text != null ? text : "");
        } catch (Throwable ignored) {
        }
    }

    public OnyxImeView(Context context) {
        super(context);
        setFocusable(true);
        setFocusableInTouchMode(true);
        setWillNotDraw(true);
        setBackgroundColor(0);
    }

    @Override
    public boolean onTouchEvent(MotionEvent event) {
        return false;
    }

    @Override
    public boolean onCheckIsTextEditor() {
        return true;
    }

    @Override
    public InputConnection onCreateInputConnection(EditorInfo outAttrs) {
        outAttrs.inputType = InputType.TYPE_CLASS_TEXT
            | InputType.TYPE_TEXT_VARIATION_SHORT_MESSAGE
            | InputType.TYPE_TEXT_FLAG_CAP_SENTENCES
            | InputType.TYPE_TEXT_FLAG_AUTO_CORRECT
            | InputType.TYPE_TEXT_FLAG_MULTI_LINE;
        outAttrs.imeOptions = EditorInfo.IME_FLAG_NO_EXTRACT_UI
            | EditorInfo.IME_FLAG_NO_FULLSCREEN
            | EditorInfo.IME_ACTION_NONE;
        if (Selection.getSelectionStart(editable) < 0) {
            Selection.setSelection(editable, editable.length());
        }
        outAttrs.initialSelStart = Selection.getSelectionStart(editable);
        outAttrs.initialSelEnd = Selection.getSelectionEnd(editable);
        if (Build.VERSION.SDK_INT >= 30) {
            outAttrs.setInitialSurroundingText(editable);
        }
        activeConnection = new OnyxInputConnection(this);
        return activeConnection;
    }

    @Override
    public boolean onKeyDown(int keyCode, KeyEvent event) {
        if (activeConnection != null && activeConnection.handleKeyEvent(event)) {
            return true;
        }
        return super.onKeyDown(keyCode, event);
    }

    @Override
    public boolean onKeyUp(int keyCode, KeyEvent event) {
        if (activeConnection != null && activeConnection.handleKeyEvent(event)) {
            return true;
        }
        return super.onKeyUp(keyCode, event);
    }

    @Override
    public boolean onKeyMultiple(int keyCode, int repeatCount, KeyEvent event) {
        if (activeConnection != null && activeConnection.handleKeyEvent(event)) {
            return true;
        }
        return super.onKeyMultiple(keyCode, repeatCount, event);
    }

    InputMethodManager imm() {
        return (InputMethodManager) getContext().getSystemService(Context.INPUT_METHOD_SERVICE);
    }

    private void resetLocalConnectionState() {
        if (activeConnection != null) {
            activeConnection.clearComposingTrackerOnly();
        }
        BaseInputConnection.removeComposingSpans(editable);
        editable.clear();
        Selection.setSelection(editable, 0);
    }

    public static void writeClipboardText(Context ctx, String text) {
        if (ctx == null) {
            return;
        }
        try {
            ClipboardManager cm = (ClipboardManager) ctx.getSystemService(Context.CLIPBOARD_SERVICE);
            if (cm != null) {
                cm.setPrimaryClip(ClipData.newPlainText("OnyxHub", text != null ? text : ""));
            }
        } catch (Throwable ignored) {
        }
    }

    public static String readClipboardText(Context ctx) {
        if (ctx == null) {
            return "";
        }
        try {
            ClipboardManager cm = (ClipboardManager) ctx.getSystemService(Context.CLIPBOARD_SERVICE);
            if (cm == null) {
                return "";
            }
            ClipData clip = cm.getPrimaryClip();
            if (clip == null || clip.getItemCount() <= 0) {
                return "";
            }
            CharSequence cs = clip.getItemAt(0).coerceToText(ctx);
            return cs != null ? cs.toString() : "";
        } catch (Throwable ignored) {
            return "";
        }
    }

    public void setTextFromApp(String text, int cursorUtf16) {
        setTextFromApp(text, cursorUtf16, cursorUtf16);
    }

    public void setTextFromApp(String text, int selStartUtf16, int selEndUtf16) {
        String safeText = text != null ? text : "";
        int len = safeText.length();
        int a = Math.max(0, Math.min(selStartUtf16, len));
        int b = Math.max(0, Math.min(selEndUtf16, len));
        if (safeText.equals(editable.toString())) {
            int curA = Math.max(0, Selection.getSelectionStart(editable));
            int curB = Math.max(0, Selection.getSelectionEnd(editable));
            if (curA == a && curB == b) {
                return;
            }
            Selection.setSelection(editable, a, b);
            if (hasFocus()) {
                InputMethodManager manager = imm();
                if (manager != null) {
                    int compStart = BaseInputConnection.getComposingSpanStart(editable);
                    int compEnd = BaseInputConnection.getComposingSpanEnd(editable);
                    manager.updateSelection(this, a, b, compStart, compEnd);
                }
            }
            return;
        }
        BaseInputConnection.removeComposingSpans(editable);
        editable.replace(0, editable.length(), safeText);
        a = Math.max(0, Math.min(selStartUtf16, editable.length()));
        b = Math.max(0, Math.min(selEndUtf16, editable.length()));
        Selection.setSelection(editable, a, b);
        if (activeConnection != null) {
            activeConnection.clearComposingTrackerOnly();
        }
        if (hasFocus()) {
            InputMethodManager manager = imm();
            if (manager != null) {
                manager.restartInput(this);
                manager.updateSelection(this, a, b, -1, -1);
            }
        }
    }

    public void showKeyboard() {
        boolean wasFocused = hasFocus();
        setVisibility(View.VISIBLE);
        requestFocus();
        if (Selection.getSelectionStart(editable) < 0) {
            Selection.setSelection(editable, editable.length());
        }
        InputMethodManager manager = imm();
        if (manager != null) {
            if (!wasFocused) {
                manager.restartInput(this);
            }
            manager.showSoftInput(this, InputMethodManager.SHOW_IMPLICIT);
        }
    }

    public void ensureKeyboardVisible() {
        setVisibility(View.VISIBLE);
        requestFocus();
        InputMethodManager manager = imm();
        if (manager != null) {
            manager.showSoftInput(this, InputMethodManager.SHOW_IMPLICIT);
        }
    }

    public void hideKeyboard() {
        resetLocalConnectionState();
        clearFocus();
        InputMethodManager manager = imm();
        if (manager != null && getWindowToken() != null) {
            manager.hideSoftInputFromWindow(getWindowToken(), 0);
        }
    }

    public void clearFocusOnly() {
        resetLocalConnectionState();
        clearFocus();
    }

    public void resetInput() {
        resetLocalConnectionState();
        InputMethodManager manager = imm();
        if (manager != null && hasFocus()) {
            manager.restartInput(this);
        }
    }

    private static final class OnyxInputConnection extends BaseInputConnection {
        private final OnyxImeView owner;
        private String lastComposing = "";
        private int batchDepth = 0;
        private int extractedToken = 0;

        OnyxInputConnection(OnyxImeView owner) {
            super(owner, true);
            this.owner = owner;
        }

        @Override
        public Editable getEditable() {
            return owner.editable;
        }

        void clearComposingTrackerOnly() {
            lastComposing = "";
        }

        private ExtractedText buildExtractedText(Editable ed) {
            ExtractedText et = new ExtractedText();
            et.text = ed.toString();
            et.startOffset = 0;
            et.partialStartOffset = -1;
            et.partialEndOffset = -1;
            et.selectionStart = Math.max(0, Selection.getSelectionStart(ed));
            et.selectionEnd = Math.max(et.selectionStart, Selection.getSelectionEnd(ed));
            return et;
        }

        private void notifySelectionChanged() {
            if (batchDepth > 0) {
                return;
            }
            InputMethodManager manager = owner.imm();
            if (manager == null) {
                return;
            }
            Editable ed = getEditable();
            int selStart = Math.max(0, Selection.getSelectionStart(ed));
            int selEnd = Math.max(selStart, Selection.getSelectionEnd(ed));
            int compStart = BaseInputConnection.getComposingSpanStart(ed);
            int compEnd = BaseInputConnection.getComposingSpanEnd(ed);
            manager.updateSelection(owner, selStart, selEnd, compStart, compEnd);
            if (extractedToken != 0) {
                manager.updateExtractedText(owner, extractedToken, buildExtractedText(ed));
            }
        }

        @Override
        public boolean beginBatchEdit() {
            batchDepth += 1;
            return super.beginBatchEdit();
        }

        @Override
        public boolean endBatchEdit() {
            boolean result = super.endBatchEdit();
            if (batchDepth > 0) {
                batchDepth -= 1;
            }
            if (batchDepth == 0) {
                notifySelectionChanged();
            }
            return result;
        }

        @Override
        public ExtractedText getExtractedText(ExtractedTextRequest request, int flags) {
            if ((flags & InputConnection.GET_EXTRACTED_TEXT_MONITOR) != 0 && request != null) {
                extractedToken = request.token;
            } else {
                extractedToken = 0;
            }
            return buildExtractedText(getEditable());
        }

        @Override
        public boolean setSelection(int start, int end) {
            Editable ed = getEditable();
            int a = Math.max(0, Math.min(start, ed.length()));
            int b = Math.max(0, Math.min(end, ed.length()));
            boolean ok = super.setSelection(a, b);
            int sCp = Character.codePointCount(ed, 0, a);
            int eCp = Character.codePointCount(ed, 0, b);
            dispatch(KIND_SELECTION, sCp, eCp, "");
            notifySelectionChanged();
            return ok;
        }

        @Override
        public boolean setComposingRegion(int start, int end) {
            Editable ed = getEditable();
            int len = ed.length();
            int a = Math.max(0, Math.min(start, len));
            int b = Math.max(0, Math.min(end, len));
            if (a > b) {
                int tmp = a;
                a = b;
                b = tmp;
            }
            int selStart = Math.max(0, Selection.getSelectionStart(ed));
            int selEnd = Math.max(selStart, Selection.getSelectionEnd(ed));
            if (a == b) {
                lastComposing = "";
            } else {
                String compSlice = ed.subSequence(a, b).toString();
                if (!compSlice.equals(lastComposing)) {
                    if (!lastComposing.isEmpty()) {
                        flushComposingAsCommit();
                    }
                    if (a <= selStart && selEnd <= b) {
                        int beforeChars = Character.codePointCount(ed, a, selStart);
                        int afterChars = Character.codePointCount(ed, selEnd, b);
                        lastComposing = compSlice;
                        if (beforeChars > 0 || afterChars > 0) {
                            dispatch(KIND_DELETE_SURROUNDING, beforeChars, afterChars, "");
                        }
                        dispatch(KIND_PREEDIT, 0, 0, lastComposing);
                    } else {
                        int aCp = Character.codePointCount(ed, 0, a);
                        int bCp = Character.codePointCount(ed, 0, b);
                        lastComposing = compSlice;
                        dispatch(KIND_SELECTION, aCp, bCp, "");
                        dispatch(KIND_PREEDIT, 0, 0, lastComposing);
                    }
                }
            }
            boolean ok = super.setComposingRegion(a, b);
            notifySelectionChanged();
            return ok;
        }

        @Override
        public boolean performContextMenuAction(int id) {
            Editable ed = getEditable();
            if (id == android.R.id.selectAll) {
                flushComposingAsCommit();
                BaseInputConnection.removeComposingSpans(ed);
                Selection.setSelection(ed, 0, ed.length());
                dispatch(KIND_ACTION, ACTION_SELECT_ALL, 0, "");
                notifySelectionChanged();
                return true;
            }
            if (id == android.R.id.copy) {
                int s = Math.max(0, Selection.getSelectionStart(ed));
                int e = Math.max(0, Selection.getSelectionEnd(ed));
                int a = Math.min(s, e);
                int b = Math.max(s, e);
                if (b > a) {
                    writeClipboardText(owner.getContext(), ed.subSequence(a, b).toString());
                    dispatch(KIND_ACTION, ACTION_COPY, 0, "");
                }
                return true;
            }
            if (id == android.R.id.cut) {
                int s = Math.max(0, Selection.getSelectionStart(ed));
                int e = Math.max(0, Selection.getSelectionEnd(ed));
                int a = Math.min(s, e);
                int b = Math.max(s, e);
                if (b > a) {
                    writeClipboardText(owner.getContext(), ed.subSequence(a, b).toString());
                    lastComposing = "";
                    BaseInputConnection.removeComposingSpans(ed);
                    ed.delete(a, b);
                    Selection.setSelection(ed, a);
                    dispatch(KIND_ACTION, ACTION_CUT, 0, "");
                    notifySelectionChanged();
                }
                return true;
            }
            if (id == android.R.id.paste
                || (Build.VERSION.SDK_INT >= 23 && id == android.R.id.pasteAsPlainText)) {
                String pasted = readClipboardText(owner.getContext());
                if (!pasted.isEmpty()) {
                    lastComposing = "";
                    replaceEditableSelection(pasted);
                    dispatch(KIND_ACTION, ACTION_PASTE, 0, pasted);
                    notifySelectionChanged();
                }
                return true;
            }
            return super.performContextMenuAction(id);
        }

        private void emitCommitSplittingNewlines(String raw) {
            if (raw.isEmpty()) {
                dispatch(KIND_COMMIT, 0, 0, "");
                return;
            }
            int len = raw.length();
            int segStart = 0;
            int i = 0;
            while (i < len) {
                char ch = raw.charAt(i);
                if (ch == '\r' || ch == '\n') {
                    if (i > segStart) {
                        dispatch(KIND_COMMIT, 0, 0, raw.substring(segStart, i));
                    }
                    dispatch(KIND_KEY, KEY_ENTER, 0, "");
                    if (ch == '\r' && i + 1 < len && raw.charAt(i + 1) == '\n') {
                        i += 2;
                    } else {
                        i += 1;
                    }
                    segStart = i;
                } else {
                    i += 1;
                }
            }
            if (segStart < len) {
                dispatch(KIND_COMMIT, 0, 0, raw.substring(segStart));
            }
        }

        private void flushComposingAsCommit() {
            if (!lastComposing.isEmpty()) {
                String pending = lastComposing;
                lastComposing = "";
                emitCommitSplittingNewlines(pending);
            }
        }

        @Override
        public boolean setComposingText(CharSequence text, int newCursorPosition) {
            lastComposing = text != null ? text.toString() : "";
            super.setComposingText(text, newCursorPosition);
            dispatch(KIND_PREEDIT, 0, 0, lastComposing);
            notifySelectionChanged();
            return true;
        }

        @Override
        public boolean commitText(CharSequence text, int newCursorPosition) {
            String value = text != null ? text.toString() : "";
            lastComposing = "";
            super.commitText(text, newCursorPosition);
            emitCommitSplittingNewlines(value);
            notifySelectionChanged();
            return true;
        }

        @Override
        public boolean finishComposingText() {
            flushComposingAsCommit();
            boolean ok = super.finishComposingText();
            notifySelectionChanged();
            return ok;
        }

        @Override
        public boolean deleteSurroundingText(int beforeLength, int afterLength) {
            int safeBefore = Math.max(0, beforeLength);
            int safeAfter = Math.max(0, afterLength);
            int beforeChars = 0;
            int afterChars = 0;
            Editable ed = getEditable();
            if (ed != null) {
                int selStart = Math.max(0, Selection.getSelectionStart(ed));
                int selEnd = Math.max(selStart, Selection.getSelectionEnd(ed));
                int compStart = BaseInputConnection.getComposingSpanStart(ed);
                int compEnd = BaseInputConnection.getComposingSpanEnd(ed);
                int anchorStart = selStart;
                int anchorEnd = selEnd;
                if (compStart >= 0 && compEnd >= compStart) {
                    anchorStart = Math.min(anchorStart, compStart);
                    anchorEnd = Math.max(anchorEnd, compEnd);
                }
                if (safeBefore > 0 && anchorStart > 0) {
                    int bStart = Math.max(0, anchorStart - safeBefore);
                    beforeChars = Character.codePointCount(ed, bStart, anchorStart);
                }
                if (safeAfter > 0 && anchorEnd < ed.length()) {
                    int aEnd = Math.min(ed.length(), anchorEnd + safeAfter);
                    afterChars = Character.codePointCount(ed, anchorEnd, aEnd);
                }
            }
            super.deleteSurroundingText(beforeLength, afterLength);
            if (beforeChars > 0 || afterChars > 0) {
                dispatch(KIND_DELETE_SURROUNDING, beforeChars, afterChars, "");
            }
            notifySelectionChanged();
            return true;
        }

        @Override
        public boolean deleteSurroundingTextInCodePoints(int beforeLength, int afterLength) {
            int beforeChars = Math.max(0, beforeLength);
            int afterChars = Math.max(0, afterLength);
            super.deleteSurroundingTextInCodePoints(beforeLength, afterLength);
            if (beforeChars > 0 || afterChars > 0) {
                dispatch(KIND_DELETE_SURROUNDING, beforeChars, afterChars, "");
            }
            notifySelectionChanged();
            return true;
        }

        @Override
        public boolean performEditorAction(int editorAction) {
            flushComposingAsCommit();
            BaseInputConnection.removeComposingSpans(getEditable());
            dispatch(KIND_KEY, KEY_ENTER, 0, "");
            notifySelectionChanged();
            return true;
        }

        @Override
        public boolean sendKeyEvent(KeyEvent event) {
            if (handleKeyEvent(event)) {
                return true;
            }
            return super.sendKeyEvent(event);
        }

        private static boolean isUnhandledSystemKey(int keyCode) {
            return keyCode == KeyEvent.KEYCODE_BACK
                || keyCode == KeyEvent.KEYCODE_VOLUME_UP
                || keyCode == KeyEvent.KEYCODE_VOLUME_DOWN
                || keyCode == KeyEvent.KEYCODE_VOLUME_MUTE
                || keyCode == KeyEvent.KEYCODE_HEADSETHOOK
                || keyCode == KeyEvent.KEYCODE_POWER
                || keyCode == KeyEvent.KEYCODE_CAMERA;
        }

        private static int mapNamedKeyCode(int keyCode) {
            switch (keyCode) {
                case KeyEvent.KEYCODE_DEL:
                    return KEY_BACKSPACE;
                case KeyEvent.KEYCODE_FORWARD_DEL:
                    return KEY_DELETE;
                case KeyEvent.KEYCODE_ENTER:
                case KeyEvent.KEYCODE_NUMPAD_ENTER:
                    return KEY_ENTER;
                case KeyEvent.KEYCODE_TAB:
                    return KEY_TAB;
                case KeyEvent.KEYCODE_DPAD_LEFT:
                    return KEY_ARROW_LEFT;
                case KeyEvent.KEYCODE_DPAD_RIGHT:
                    return KEY_ARROW_RIGHT;
                case KeyEvent.KEYCODE_DPAD_UP:
                    return KEY_ARROW_UP;
                case KeyEvent.KEYCODE_DPAD_DOWN:
                    return KEY_ARROW_DOWN;
                case KeyEvent.KEYCODE_MOVE_HOME:
                    return KEY_HOME;
                case KeyEvent.KEYCODE_MOVE_END:
                    return KEY_END;
                default:
                    return 0;
            }
        }

        private static boolean isSkinTone(int cp) {
            return cp >= 0x1F3FB && cp <= 0x1F3FF;
        }

        private static boolean isRegionalIndicator(int cp) {
            return cp >= 0x1F1E6 && cp <= 0x1F1FF;
        }

        private static int lastEmojiClusterStart(CharSequence cs, int end) {
            if (end <= 0) {
                return 0;
            }
            int pos = end;
            int lastCp = Character.codePointBefore(cs, pos);

            // Handle regional indicator flag pairs (e.g. 🇹🇷, 🇺🇸) cleanly in pairs.
            if (isRegionalIndicator(lastCp)) {
                int scan = pos;
                int count = 0;
                while (scan > 0) {
                    int ri = Character.codePointBefore(cs, scan);
                    if (!isRegionalIndicator(ri)) {
                        break;
                    }
                    scan -= Character.charCount(ri);
                    count += 1;
                }
                int consume = (count >= 2 && (count % 2) == 0) ? 2 : 1;
                for (int k = 0; k < consume && pos > 0; k++) {
                    int ri = Character.codePointBefore(cs, pos);
                    pos -= Character.charCount(ri);
                }
                return pos;
            }

            // Handle subdivision tag sequences (e.g. 🏴󠁧󠁢󠁥󠁮󠁧󠁿 ending in U+E007F).
            if (lastCp == 0xE007F) {
                pos -= Character.charCount(lastCp);
                while (pos > 0) {
                    int t = Character.codePointBefore(cs, pos);
                    pos -= Character.charCount(t);
                    if (t < 0xE0020 || t > 0xE007E) {
                        break;
                    }
                }
                return pos;
            }

            // Consume one emoji segment (modifiers/VS16/keycap + base), then follow any ZWJ chains.
            while (pos > 0) {
                while (pos > 0) {
                    int mod = Character.codePointBefore(cs, pos);
                    if (mod == 0xFE0F || mod == 0xFE0E || mod == 0x20E3 || isSkinTone(mod)) {
                        pos -= Character.charCount(mod);
                    } else {
                        break;
                    }
                }
                if (pos > 0) {
                    int base = Character.codePointBefore(cs, pos);
                    pos -= Character.charCount(base);
                }
                if (pos > 0 && Character.codePointBefore(cs, pos) == 0x200D) {
                    pos -= Character.charCount(0x200D);
                    continue;
                }
                break;
            }
            return pos;
        }

        private void replaceEditableSelection(String text) {
            Editable ed = getEditable();
            BaseInputConnection.removeComposingSpans(ed);
            int selStart = Math.max(0, Selection.getSelectionStart(ed));
            int selEnd = Math.max(selStart, Selection.getSelectionEnd(ed));
            ed.replace(selStart, selEnd, text);
            int nextPos = selStart + text.length();
            Selection.setSelection(ed, nextPos);
        }

        boolean handleKeyEvent(KeyEvent event) {
            if (event == null) {
                return false;
            }
            int keyCode = event.getKeyCode();
            if (isUnhandledSystemKey(keyCode)) {
                return false;
            }

            int action = event.getAction();
            if (action == KeyEvent.ACTION_MULTIPLE) {
                String chars = event.getCharacters();
                if (chars != null && !chars.isEmpty()) {
                    lastComposing = "";
                    replaceEditableSelection(chars);
                    emitCommitSplittingNewlines(chars);
                    notifySelectionChanged();
                    return true;
                }
                return false;
            }

            boolean shift = event.isShiftPressed();
            boolean ctrl = event.isCtrlPressed();
            boolean alt = event.isAltPressed();
            int mods = (shift ? MOD_SHIFT : 0) | (ctrl ? MOD_CTRL : 0) | (alt ? MOD_ALT : 0);

            if (ctrl && !alt) {
                int ctxAction = 0;
                if (keyCode == KeyEvent.KEYCODE_A) {
                    ctxAction = android.R.id.selectAll;
                } else if (keyCode == KeyEvent.KEYCODE_C) {
                    ctxAction = android.R.id.copy;
                } else if (keyCode == KeyEvent.KEYCODE_X) {
                    ctxAction = android.R.id.cut;
                } else if (keyCode == KeyEvent.KEYCODE_V) {
                    ctxAction = android.R.id.paste;
                }
                if (ctxAction != 0) {
                    if (action == KeyEvent.ACTION_DOWN) {
                        performContextMenuAction(ctxAction);
                        return true;
                    }
                    return action == KeyEvent.ACTION_UP;
                }
            }

            int namedKey = mapNamedKeyCode(keyCode);
            int unicode = event.getUnicodeChar();
            boolean isPrintable = unicode != 0
                && (unicode & KeyCharacterMap.COMBINING_ACCENT) == 0
                && !Character.isISOControl(unicode);

            if (action == KeyEvent.ACTION_UP) {
                return namedKey != 0 || isPrintable;
            }

            if (action != KeyEvent.ACTION_DOWN) {
                return false;
            }

            if (keyCode == KeyEvent.KEYCODE_DEL && !lastComposing.isEmpty()) {
                int cpBefore = Character.codePointBefore(lastComposing, lastComposing.length());
                int cut = Character.charCount(cpBefore);
                lastComposing = lastComposing.substring(0, lastComposing.length() - cut);
                super.setComposingText(lastComposing, 1);
                dispatch(KIND_PREEDIT, 0, 0, lastComposing);
                notifySelectionChanged();
                return true;
            }

            if (namedKey != 0) {
                Editable ed = getEditable();
                boolean dispatchedExplicitDelete = false;
                if (namedKey == KEY_ENTER) {
                    flushComposingAsCommit();
                    replaceEditableSelection("\n");
                } else if (namedKey == KEY_BACKSPACE) {
                    lastComposing = "";
                    BaseInputConnection.removeComposingSpans(ed);
                    int s = Math.max(0, Selection.getSelectionStart(ed));
                    int e = Math.max(0, Selection.getSelectionEnd(ed));
                    int selStart = Math.min(s, e);
                    int selEnd = Math.max(s, e);
                    if (selEnd > selStart) {
                        ed.delete(selStart, selEnd);
                        Selection.setSelection(ed, selStart);
                    } else if (selStart > 0) {
                        int delStart = lastEmojiClusterStart(ed, selStart);
                        int cpCount = Character.codePointCount(ed, delStart, selStart);
                        ed.delete(delStart, selStart);
                        Selection.setSelection(ed, delStart);
                        if (cpCount > 1) {
                            dispatch(KIND_DELETE_SURROUNDING, cpCount, 0, "");
                            dispatchedExplicitDelete = true;
                        }
                    }
                } else if (namedKey == KEY_DELETE) {
                    lastComposing = "";
                    BaseInputConnection.removeComposingSpans(ed);
                    int s = Math.max(0, Selection.getSelectionStart(ed));
                    int e = Math.max(0, Selection.getSelectionEnd(ed));
                    int selStart = Math.min(s, e);
                    int selEnd = Math.max(s, e);
                    if (selEnd > selStart) {
                        ed.delete(selStart, selEnd);
                        Selection.setSelection(ed, selStart);
                    } else if (selEnd < ed.length()) {
                        int cp = Character.codePointAt(ed, selEnd);
                        ed.delete(selEnd, selEnd + Character.charCount(cp));
                        Selection.setSelection(ed, selStart);
                    }
                } else {
                    flushComposingAsCommit();
                    BaseInputConnection.removeComposingSpans(ed);
                    if (!ctrl) {
                        int anchor = Math.max(0, Selection.getSelectionStart(ed));
                        int focus = Math.max(0, Selection.getSelectionEnd(ed));
                        if (namedKey == KEY_ARROW_LEFT) {
                            if (!shift && anchor != focus) {
                                Selection.setSelection(ed, Math.min(anchor, focus));
                            } else if (focus > 0) {
                                int cp = Character.codePointBefore(ed, focus);
                                int next = focus - Character.charCount(cp);
                                if (shift) {
                                    Selection.setSelection(ed, anchor, next);
                                } else {
                                    Selection.setSelection(ed, next);
                                }
                            }
                        } else if (namedKey == KEY_ARROW_RIGHT) {
                            if (!shift && anchor != focus) {
                                Selection.setSelection(ed, Math.max(anchor, focus));
                            } else if (focus < ed.length()) {
                                int cp = Character.codePointAt(ed, focus);
                                int next = focus + Character.charCount(cp);
                                if (shift) {
                                    Selection.setSelection(ed, anchor, next);
                                } else {
                                    Selection.setSelection(ed, next);
                                }
                            }
                        } else if (namedKey == KEY_HOME) {
                            if (shift) {
                                Selection.setSelection(ed, anchor, 0);
                            } else {
                                Selection.setSelection(ed, 0);
                            }
                        } else if (namedKey == KEY_END) {
                            if (shift) {
                                Selection.setSelection(ed, anchor, ed.length());
                            } else {
                                Selection.setSelection(ed, ed.length());
                            }
                        }
                    }
                }
                if (!dispatchedExplicitDelete) {
                    dispatch(KIND_KEY, namedKey, mods, "");
                }
                notifySelectionChanged();
                return true;
            }

            if (isPrintable) {
                flushComposingAsCommit();
                String chStr = new String(Character.toChars(unicode));
                replaceEditableSelection(chStr);
                dispatch(KIND_COMMIT, 0, 0, chStr);
                notifySelectionChanged();
                return true;
            }

            return false;
        }
    }
}
