package org.obsidianchat.app;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;

/** Internal non-exported receiver for scheduled background-service restarts. */
public final class OnyxRestartReceiver extends BroadcastReceiver {
    @Override
    public void onReceive(Context context, Intent intent) {
        if (context == null || intent == null) {
            return;
        }
        if (OnyxBackgroundService.ACTION_RESTART_BG.equals(intent.getAction())) {
            if (OnyxBackgroundService.isEnabled(context)) {
                OnyxBackgroundService.startServiceIfAllowed(context, false, false);
            }
        }
    }
}
