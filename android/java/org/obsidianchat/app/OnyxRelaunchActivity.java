package org.obsidianchat.app;

import android.app.Activity;
import android.content.Intent;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;

/**
 * Tiny invisible screen running in its own process. It ends the old OnyxHub process
 * (whose native UI loop can no longer be restarted) and reopens OnyxHub cleanly.
 */
public final class OnyxRelaunchActivity extends Activity {
    public static final String EXTRA_STALE_PID = "stale_pid";
    public static final String EXTRA_FORWARD_INTENT = "forward_intent";

    @Override
    @SuppressWarnings("deprecation")
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        Intent self = getIntent();
        int stalePid = self != null ? self.getIntExtra(EXTRA_STALE_PID, 0) : 0;
        final Intent forward = self != null ? (Intent) self.getParcelableExtra(EXTRA_FORWARD_INTENT) : null;

        if (stalePid > 0 && stalePid != android.os.Process.myPid()) {
            try {
                android.os.Process.killProcess(stalePid);
            } catch (Throwable ignored) {
            }
        }

        new Handler(Looper.getMainLooper()).postDelayed(new Runnable() {
            @Override
            public void run() {
                try {
                    Intent launch = new Intent(OnyxRelaunchActivity.this, OnyxMainActivity.class);
                    if (forward != null) {
                        if (forward.getAction() != null) {
                            launch.setAction(forward.getAction());
                        }
                        if (forward.getType() != null) {
                            launch.setType(forward.getType());
                        }
                        if (forward.getExtras() != null) {
                            launch.putExtras(forward.getExtras());
                        }
                        if (forward.getClipData() != null) {
                            launch.setClipData(forward.getClipData());
                        }
                        launch.addFlags(forward.getFlags()
                            & Intent.FLAG_GRANT_READ_URI_PERMISSION);
                    }
                    launch.putExtra(OnyxMainActivity.EXTRA_RELAUNCHED, true);
                    launch.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TASK);
                    startActivity(launch);
                } catch (Throwable ignored) {
                }
                finish();
                overridePendingTransition(0, 0);
            }
        }, 150);
    }
}
