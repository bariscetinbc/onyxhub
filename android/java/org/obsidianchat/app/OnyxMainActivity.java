package org.obsidianchat.app;

import android.app.Activity;
import android.app.NativeActivity;
import android.content.Intent;
import android.content.res.Configuration;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.view.HapticFeedbackConstants;
import android.view.View;
import android.view.Window;
import android.view.WindowInsetsController;

public final class OnyxMainActivity extends NativeActivity {
    public static final String EXTRA_RELAUNCHED = "onyxhub_relaunched";
    private static final int REQ_PICK_FILE = 4101;

    // The native UI event loop can only be created once per process. When the background
    // service keeps the process alive after this screen was closed, opening OnyxHub again
    // must start in a fresh process, otherwise the app would close immediately.
    private static boolean sNativeUiStarted = false;
    private static volatile boolean sIsResumed = false;

    public static boolean isForeground() {
        return sIsResumed;
    }

    private static native boolean nativeOnBackPressed();
    private static native void nativeOnActivityDestroy();
    private static native void nativeOnConfigChanged();
    private static native void nativeOnFilePicked(String path);

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        boolean needsFreshProcess = sNativeUiStarted;
        Intent launch = getIntent();
        boolean alreadyRelaunched = launch != null && launch.getBooleanExtra(EXTRA_RELAUNCHED, false);
        sNativeUiStarted = true;
        super.onCreate(savedInstanceState);
        if (launch != null && alreadyRelaunched) {
            launch.removeExtra(EXTRA_RELAUNCHED);
            setIntent(launch);
        }
        if (needsFreshProcess && !alreadyRelaunched) {
            relaunchInFreshProcess(this);
        }
    }

    @Override
    protected void onResume() {
        sIsResumed = true;
        super.onResume();
        try {
            OnyxWebViewHost.onHostResume();
        } catch (Throwable ignored) {
        }
    }

    @Override
    protected void onPause() {
        sIsResumed = false;
        super.onPause();
        try {
            OnyxWebViewHost.onHostPause();
            OnyxWebViewHost.flushCookies();
        } catch (Throwable ignored) {
        }
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        if (intent != null) {
            setIntent(intent);
        }
    }

    @Override
    public void onConfigurationChanged(Configuration newConfig) {
        super.onConfigurationChanged(newConfig);
        try {
            System.loadLibrary("obsidian_chat");
            nativeOnConfigChanged();
        } catch (Throwable ignored) {
        }
    }

    @Override
    @SuppressWarnings("deprecation")
    public void onBackPressed() {
        boolean handled = false;
        try {
            System.loadLibrary("obsidian_chat");
            handled = nativeOnBackPressed();
        } catch (Throwable ignored) {
        }
        if (!handled) {
            // Never finish() the native screen on Back: keep OnyxHub alive in the background.
            moveTaskToBack(true);
        }
    }

    @Override
    @SuppressWarnings("deprecation")
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        if (requestCode == REQ_PICK_FILE) {
            final Uri pickedUri = (resultCode == RESULT_OK && data != null) ? data.getData() : null;
            if (pickedUri == null) {
                try {
                    System.loadLibrary("obsidian_chat");
                    nativeOnFilePicked("");
                } catch (Throwable ignored) {
                }
                return;
            }
            final Activity act = this;
            Thread copyThread = new Thread(new Runnable() {
                @Override
                public void run() {
                    String path = "";
                    try {
                        path = OnyxShareHelper.copyExternalContentUriToInbox(act, pickedUri, null);
                    } catch (Throwable ignored) {
                    }
                    try {
                        System.loadLibrary("obsidian_chat");
                        nativeOnFilePicked(path != null ? path : "");
                    } catch (Throwable ignored) {
                    }
                }
            }, "onyxhub-file-pick");
            copyThread.start();
        }
    }

    @SuppressWarnings("deprecation")
    public static void openFilePicker(final Activity activity) {
        if (activity == null || activity.isFinishing() || activity.isDestroyed()) {
            try {
                nativeOnFilePicked("");
            } catch (Throwable ignored) {
            }
            return;
        }
        try {
            Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT);
            intent.addCategory(Intent.CATEGORY_OPENABLE);
            intent.setType("*/*");
            activity.startActivityForResult(intent, REQ_PICK_FILE);
        } catch (Throwable ignored) {
            try {
                nativeOnFilePicked("");
            } catch (Throwable ignored2) {
            }
        }
    }

    public static void performHaptic(Activity activity, int kind) {
        if (activity == null || activity.isFinishing() || activity.isDestroyed()) {
            return;
        }
        try {
            Window w = activity.getWindow();
            View decor = w != null ? w.getDecorView() : null;
            if (decor == null) {
                return;
            }
            int constant;
            if (kind == 1) {
                constant = HapticFeedbackConstants.LONG_PRESS;
            } else if (kind == 2) {
                constant = HapticFeedbackConstants.CLOCK_TICK;
            } else {
                constant = HapticFeedbackConstants.VIRTUAL_KEY;
            }
            decor.performHapticFeedback(constant);
        } catch (Throwable ignored) {
        }
    }

    @SuppressWarnings("deprecation")
    public static void setSystemBarsLight(Activity activity, boolean light) {
        if (activity == null || activity.isFinishing() || activity.isDestroyed()) {
            return;
        }
        try {
            Window window = activity.getWindow();
            if (window == null) {
                return;
            }
            if (Build.VERSION.SDK_INT >= 30) {
                WindowInsetsController ctrl = window.getInsetsController();
                if (ctrl != null) {
                    int mask = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS
                        | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
                    ctrl.setSystemBarsAppearance(light ? mask : 0, mask);
                }
            } else if (Build.VERSION.SDK_INT >= 23) {
                View decor = window.getDecorView();
                if (decor != null) {
                    int flags = decor.getSystemUiVisibility();
                    if (light) {
                        flags |= View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR;
                        if (Build.VERSION.SDK_INT >= 26) {
                            flags |= View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR;
                        }
                    } else {
                        flags &= ~View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR;
                        if (Build.VERSION.SDK_INT >= 26) {
                            flags &= ~View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR;
                        }
                    }
                    decor.setSystemUiVisibility(flags);
                }
            }
        } catch (Throwable ignored) {
        }
    }

    @Override
    protected void onDestroy() {
        sIsResumed = false;
        try {
            OnyxNativeComposer.destroy();
        } catch (Throwable ignored) {
        }
        try {
            OnyxWebViewHost.closeAll(this);
        } catch (Throwable ignored) {
        }
        try {
            System.loadLibrary("obsidian_chat");
            nativeOnActivityDestroy();
        } catch (Throwable ignored) {
        }
        super.onDestroy();
    }

    private static void relaunchInFreshProcess(final Activity activity) {
        try {
            Intent trampoline = new Intent(activity, OnyxRelaunchActivity.class);
            trampoline.putExtra(OnyxRelaunchActivity.EXTRA_STALE_PID, android.os.Process.myPid());
            Intent current = activity.getIntent();
            if (current != null) {
                trampoline.putExtra(OnyxRelaunchActivity.EXTRA_FORWARD_INTENT, new Intent(current));
            }
            trampoline.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
            activity.startActivity(trampoline);
            activity.overridePendingTransition(0, 0);
        } catch (Throwable ignored) {
        }
        activity.finish();
    }
}
