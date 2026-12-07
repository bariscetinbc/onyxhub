package org.obsidianchat.app;

import android.app.Activity;
import android.app.NativeActivity;
import android.content.Intent;
import android.content.res.Configuration;
import android.os.Bundle;

public final class OnyxMainActivity extends NativeActivity {
    public static final String EXTRA_RELAUNCHED = "onyxhub_relaunched";

    // The native UI event loop can only be created once per process. When the background
    // service keeps the process alive after this screen was closed, opening OnyxHub again
    // must start in a fresh process, otherwise the app would close immediately.
    private static boolean sNativeUiStarted = false;

    private static native boolean nativeOnBackPressed();
    private static native void nativeOnActivityDestroy();
    private static native void nativeOnConfigChanged();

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
    protected void onPause() {
        super.onPause();
        try {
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
    protected void onDestroy() {
        try {
            OnyxNativeComposer.destroy();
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
