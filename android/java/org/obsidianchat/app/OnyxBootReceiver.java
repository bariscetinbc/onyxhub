package org.obsidianchat.app;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;

public final class OnyxBootReceiver extends BroadcastReceiver {
    @Override
    public void onReceive(Context context, Intent intent) {
        if (context == null || intent == null) {
            return;
        }
        String action = intent.getAction();
        if (Intent.ACTION_BOOT_COMPLETED.equals(action)
            || Intent.ACTION_MY_PACKAGE_REPLACED.equals(action)) {
            if (OnyxBackgroundService.isEnabled(context)) {
                boolean fromBoot = Intent.ACTION_BOOT_COMPLETED.equals(action);
                OnyxBackgroundService.startServiceIfAllowed(context, false, fromBoot);
            }
        }
    }
}
