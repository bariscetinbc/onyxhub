package org.obsidianchat.app;

import android.app.Activity;
import android.app.AlarmManager;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.RemoteInput;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.content.pm.ServiceInfo;
import android.net.Uri;
import android.os.Build;
import android.os.IBinder;
import android.os.PowerManager;
import android.os.SystemClock;
import android.provider.Settings;

import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicInteger;

public final class OnyxBackgroundService extends Service {
    public static final String ACTION_RESTART_BG = "org.obsidianchat.app.ACTION_RESTART_BG";
    private static final String EXTRA_FROM_BOOT = "onyxhub_from_boot";
    private static final String PREFS_NAME = "onyxhub_bg";
    private static final String KEY_ENABLED = "enabled";
    private static final String BG_CHANNEL_ID = "onyxhub_background_sync";
    private static final String MSG_CHANNEL_ID = "obsidian_messages";
    private static final int BG_NOTIF_ID = 1002;
    private static final int PERM_REQ_NOTIF = 2002;
    private static final int RESTART_REQ_CODE = 1009;

    private static volatile boolean sRunning = false;
    private volatile boolean mTimedOut = false;
    private volatile boolean mStartFailed = false;
    private static final AtomicBoolean sNativeBooted = new AtomicBoolean(false);
    private static final AtomicInteger sMsgNotifSeq = new AtomicInteger(0);

    private static native void nativeStartBackgroundSync(Context appContext, String dataDir);

    public static boolean isEnabled(Context ctx) {
        if (ctx == null) {
            return false;
        }
        SharedPreferences prefs = ctx.getApplicationContext().getSharedPreferences(PREFS_NAME, MODE_PRIVATE);
        return prefs.getBoolean(KEY_ENABLED, false);
    }

    public static void setEnabled(Context ctx, boolean enabled) {
        if (ctx == null) {
            return;
        }
        Context appCtx = ctx.getApplicationContext();
        appCtx.getSharedPreferences(PREFS_NAME, MODE_PRIVATE)
            .edit()
            .putBoolean(KEY_ENABLED, enabled)
            .apply();
        if (enabled) {
            startServiceIfAllowed(appCtx, OnyxMainActivity.isForeground(), false);
        } else {
            cancelScheduledRestart(appCtx);
            try {
                appCtx.stopService(new Intent(appCtx, OnyxBackgroundService.class));
            } catch (Throwable ignored) {
            }
        }
    }

    public static void startServiceIfAllowed(Context ctx) {
        startServiceIfAllowed(ctx, OnyxMainActivity.isForeground(), false);
    }

    public static void startServiceIfAllowed(Context ctx, boolean fromForeground, boolean fromBoot) {
        if (ctx == null || !isEnabled(ctx)) {
            return;
        }
        Context appCtx = ctx.getApplicationContext();
        // On Android 12+ (API 31+), starting a foreground service while backgrounded is blocked
        // unless the user granted battery-optimization exemption; avoid triggering FGS crashes.
        if (!fromForeground && Build.VERSION.SDK_INT >= 31 && !isIgnoringBatteryOptimizations(appCtx)) {
            return;
        }
        Intent intent = new Intent(appCtx, OnyxBackgroundService.class);
        if (fromBoot) {
            intent.putExtra(EXTRA_FROM_BOOT, true);
        }
        try {
            if (Build.VERSION.SDK_INT >= 26) {
                appCtx.startForegroundService(intent);
            } else {
                appCtx.startService(intent);
            }
        } catch (Throwable ignored) {
        }
    }

    public static boolean isRunning() {
        return sRunning;
    }

    public static boolean hasNotificationPermission(Context ctx) {
        if (ctx == null || Build.VERSION.SDK_INT < 33) {
            return true;
        }
        return ctx.checkSelfPermission("android.permission.POST_NOTIFICATIONS")
            == PackageManager.PERMISSION_GRANTED;
    }

    public static void requestNotificationPermission(Activity activity) {
        if (activity == null || Build.VERSION.SDK_INT < 33) {
            return;
        }
        try {
            activity.requestPermissions(new String[]{"android.permission.POST_NOTIFICATIONS"}, PERM_REQ_NOTIF);
        } catch (Throwable ignored) {
        }
    }

    public static boolean isIgnoringBatteryOptimizations(Context ctx) {
        if (ctx == null || Build.VERSION.SDK_INT < 23) {
            return true;
        }
        try {
            PowerManager pm = (PowerManager) ctx.getApplicationContext().getSystemService(POWER_SERVICE);
            return pm != null && pm.isIgnoringBatteryOptimizations(ctx.getPackageName());
        } catch (Throwable ignored) {
            return false;
        }
    }

    public static void requestIgnoreBatteryOptimizations(Activity activity) {
        if (activity == null || Build.VERSION.SDK_INT < 23) {
            return;
        }
        String pkg = activity.getPackageName();
        try {
            Intent intent = new Intent(
                Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS,
                Uri.parse("package:" + pkg)
            );
            intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
            activity.startActivity(intent);
        } catch (Throwable err) {
            try {
                Intent fallback = new Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS);
                fallback.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
                activity.startActivity(fallback);
            } catch (Throwable ignored) {
            }
        }
    }

    public static void openAppBatterySettings(Activity activity) {
        if (activity == null) {
            return;
        }
        String pkg = activity.getPackageName();
        try {
            Intent intent = new Intent(
                Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                Uri.parse("package:" + pkg)
            );
            intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
            activity.startActivity(intent);
        } catch (Throwable err) {
            if (Build.VERSION.SDK_INT >= 23) {
                try {
                    Intent fallback = new Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS);
                    fallback.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
                    activity.startActivity(fallback);
                } catch (Throwable ignored) {
                }
            }
        }
    }

    private static PendingIntent buildRestartPendingIntent(Context ctx) {
        Context appCtx = ctx.getApplicationContext();
        Intent restartIntent = new Intent(appCtx, OnyxRestartReceiver.class);
        restartIntent.setAction(ACTION_RESTART_BG);
        int flags = PendingIntent.FLAG_UPDATE_CURRENT;
        if (Build.VERSION.SDK_INT >= 23) {
            flags |= PendingIntent.FLAG_IMMUTABLE;
        }
        return PendingIntent.getBroadcast(appCtx, RESTART_REQ_CODE, restartIntent, flags);
    }

    private static void scheduleRestartIfEnabled(Context ctx, long delayMs) {
        if (ctx == null || !isEnabled(ctx)) {
            return;
        }
        // On Android 12+, starting a foreground service from a background alarm is blocked
        // unless battery optimizations are ignored; avoid triggering FGS crash loops.
        if (Build.VERSION.SDK_INT >= 31 && !isIgnoringBatteryOptimizations(ctx)) {
            return;
        }
        try {
            AlarmManager am = (AlarmManager) ctx.getApplicationContext().getSystemService(ALARM_SERVICE);
            if (am == null) {
                return;
            }
            PendingIntent pi = buildRestartPendingIntent(ctx);
            long triggerAt = SystemClock.elapsedRealtime() + Math.max(1000L, delayMs);
            if (Build.VERSION.SDK_INT >= 23) {
                am.setAndAllowWhileIdle(AlarmManager.ELAPSED_REALTIME_WAKEUP, triggerAt, pi);
            } else {
                am.set(AlarmManager.ELAPSED_REALTIME_WAKEUP, triggerAt, pi);
            }
        } catch (Throwable ignored) {
        }
    }

    private static void cancelScheduledRestart(Context ctx) {
        if (ctx == null) {
            return;
        }
        try {
            AlarmManager am = (AlarmManager) ctx.getApplicationContext().getSystemService(ALARM_SERVICE);
            if (am != null) {
                am.cancel(buildRestartPendingIntent(ctx));
            }
        } catch (Throwable ignored) {
        }
    }

    public static void postMessageNotification(Context ctx, String title, String body) {
        postMessageNotification(ctx, 0L, 0L, "", title, body);
    }

    public static void postMessageNotification(
        Context ctx,
        long accountId,
        long chatId,
        String title,
        String body
    ) {
        postMessageNotification(ctx, accountId, chatId, "", title, body);
    }

    public static void postMessageNotification(
        Context ctx,
        long accountId,
        long chatId,
        String chatJid,
        String title,
        String body
    ) {
        if (ctx == null) {
            return;
        }
        String safeJid = chatJid != null ? chatJid : "";
        Context appCtx = ctx.getApplicationContext();
        NotificationManager nm = (NotificationManager) appCtx.getSystemService(NOTIFICATION_SERVICE);
        if (nm == null) {
            return;
        }
        if (Build.VERSION.SDK_INT >= 26) {
            if (nm.getNotificationChannel(MSG_CHANNEL_ID) == null) {
                NotificationChannel ch = new NotificationChannel(
                    MSG_CHANNEL_ID,
                    "Messages",
                    NotificationManager.IMPORTANCE_HIGH
                );
                ch.enableVibration(true);
                nm.createNotificationChannel(ch);
            }
        }

        int notifId;
        if (accountId > 0 && (chatId > 0 || !safeJid.isEmpty())) {
            int h = 17;
            h = 31 * h + (int) (accountId ^ (accountId >>> 32));
            h = 31 * h + (int) (chatId ^ (chatId >>> 32));
            h = 31 * h + safeJid.hashCode();
            notifId = 3000 + ((h & 0x7FFFFFFF) % 10000);
        } else {
            notifId = 3000 + ((sMsgNotifSeq.getAndIncrement() & 0x7FFFFFFF) % 64);
        }
        Notification.Builder builder = Build.VERSION.SDK_INT >= 26
            ? new Notification.Builder(appCtx, MSG_CHANNEL_ID)
            : new Notification.Builder(appCtx);

        builder
            .setSmallIcon(android.R.drawable.stat_notify_chat)
            .setColor(0xFFE5192B)
            .setContentTitle(title != null ? title : "OnyxHub")
            .setContentText(body != null ? body : "New message")
            .setAutoCancel(true);

        if (Build.VERSION.SDK_INT >= 21) {
            builder.setCategory(Notification.CATEGORY_MESSAGE);
        }

        if (accountId > 0 && (chatId > 0 || !safeJid.isEmpty())) {
            Intent replyIntent = new Intent(appCtx, OnyxNotificationActionReceiver.class);
            replyIntent.setAction(OnyxNotificationActionReceiver.ACTION_REPLY);
            replyIntent.putExtra(OnyxNotificationActionReceiver.EXTRA_ACCOUNT_ID, accountId);
            replyIntent.putExtra(OnyxNotificationActionReceiver.EXTRA_CHAT_ID, chatId);
            replyIntent.putExtra(OnyxNotificationActionReceiver.EXTRA_CHAT_JID, safeJid);
            replyIntent.putExtra(OnyxNotificationActionReceiver.EXTRA_NOTIF_ID, notifId);
            int replyFlags = PendingIntent.FLAG_UPDATE_CURRENT;
            if (Build.VERSION.SDK_INT >= 31) {
                replyFlags |= PendingIntent.FLAG_MUTABLE;
            }
            PendingIntent replyPi = PendingIntent.getBroadcast(appCtx, notifId * 4 + 1, replyIntent, replyFlags);
            RemoteInput remoteInput = new RemoteInput.Builder(OnyxNotificationActionReceiver.KEY_QUICK_REPLY)
                .setLabel("Reply…")
                .build();
            Notification.Action replyAction = new Notification.Action.Builder(
                android.R.drawable.ic_menu_send,
                "Reply",
                replyPi
            ).addRemoteInput(remoteInput).build();
            builder.addAction(replyAction);

            Intent readIntent = new Intent(appCtx, OnyxNotificationActionReceiver.class);
            readIntent.setAction(OnyxNotificationActionReceiver.ACTION_MARK_READ);
            readIntent.putExtra(OnyxNotificationActionReceiver.EXTRA_ACCOUNT_ID, accountId);
            readIntent.putExtra(OnyxNotificationActionReceiver.EXTRA_CHAT_ID, chatId);
            readIntent.putExtra(OnyxNotificationActionReceiver.EXTRA_CHAT_JID, safeJid);
            readIntent.putExtra(OnyxNotificationActionReceiver.EXTRA_NOTIF_ID, notifId);
            int readFlags = PendingIntent.FLAG_UPDATE_CURRENT;
            if (Build.VERSION.SDK_INT >= 23) {
                readFlags |= PendingIntent.FLAG_IMMUTABLE;
            }
            PendingIntent readPi = PendingIntent.getBroadcast(appCtx, notifId * 4 + 2, readIntent, readFlags);
            Notification.Action readAction = new Notification.Action.Builder(
                android.R.drawable.checkbox_on_background,
                "Mark Read",
                readPi
            ).build();
            builder.addAction(readAction);
        }

        PendingIntent pi = buildLaunchPendingIntent(appCtx);
        if (pi != null) {
            builder.setContentIntent(pi);
        }

        try {
            nm.notify(notifId, builder.build());
        } catch (Throwable ignored) {
        }
    }

    private static PendingIntent buildLaunchPendingIntent(Context ctx) {
        Intent launch = ctx.getPackageManager().getLaunchIntentForPackage(ctx.getPackageName());
        if (launch == null) {
            return null;
        }
        int piFlags = PendingIntent.FLAG_UPDATE_CURRENT;
        if (Build.VERSION.SDK_INT >= 23) {
            piFlags |= PendingIntent.FLAG_IMMUTABLE;
        }
        return PendingIntent.getActivity(ctx, 0, launch, piFlags);
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        mTimedOut = false;
        mStartFailed = false;
        // If Android auto-restarted this service with a null intent while backgrounded on API 31+
        // without battery exemption, exit cleanly instead of throwing ForegroundServiceStartNotAllowed.
        if (intent == null
            && Build.VERSION.SDK_INT >= 31
            && !OnyxMainActivity.isForeground()
            && !isIgnoringBatteryOptimizations(this)) {
            sRunning = false;
            stopSelf();
            return START_NOT_STICKY;
        }
        boolean fromBoot = intent != null && intent.getBooleanExtra(EXTRA_FROM_BOOT, false);
        ensureBackgroundChannel();
        Notification notification = buildForegroundNotification();

        try {
            if (Build.VERSION.SDK_INT >= 34) {
                startForeground(BG_NOTIF_ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_REMOTE_MESSAGING);
            } else if (Build.VERSION.SDK_INT >= 29) {
                startForeground(BG_NOTIF_ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC);
            } else {
                startForeground(BG_NOTIF_ID, notification);
            }
        } catch (Throwable err) {
            // Android 15 (API 35+) forbids starting dataSync FGS from BOOT_COMPLETED; avoid fallback crash.
            boolean allowDataSyncFallback = Build.VERSION.SDK_INT >= 29
                && !(fromBoot && Build.VERSION.SDK_INT >= 35);
            if (allowDataSyncFallback) {
                try {
                    startForeground(BG_NOTIF_ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC);
                } catch (Throwable ignored) {
                    mStartFailed = true;
                    sRunning = false;
                    stopSelf();
                    return START_NOT_STICKY;
                }
            } else {
                mStartFailed = true;
                sRunning = false;
                stopSelf();
                return START_NOT_STICKY;
            }
        }

        if (!isEnabled(this)) {
            sRunning = false;
            try {
                if (Build.VERSION.SDK_INT >= 24) {
                    stopForeground(STOP_FOREGROUND_REMOVE);
                } else {
                    stopForeground(true);
                }
            } catch (Throwable ignored) {
            }
            stopSelf();
            return START_NOT_STICKY;
        }

        sRunning = true;
        if (sNativeBooted.compareAndSet(false, true)) {
            final Context appCtx = getApplicationContext();
            final String dataDir = appCtx.getFilesDir().getAbsolutePath();
            Thread bootThread = new Thread(new Runnable() {
                @Override
                public void run() {
                    try {
                        System.loadLibrary("obsidian_chat");
                        nativeStartBackgroundSync(appCtx, dataDir);
                    } catch (Throwable err) {
                        sNativeBooted.set(false);
                    }
                }
            }, "onyxhub-bg-boot");
            bootThread.start();
        }
        // Use START_NOT_STICKY so Android 12–16 never auto-restarts this foreground service
        // in the background without foreground-service exemption.
        return START_NOT_STICKY;
    }

    private void ensureBackgroundChannel() {
        if (Build.VERSION.SDK_INT < 26) {
            return;
        }
        NotificationManager nm = (NotificationManager) getSystemService(NOTIFICATION_SERVICE);
        if (nm == null) {
            return;
        }
        if (nm.getNotificationChannel(BG_CHANNEL_ID) == null) {
            NotificationChannel ch = new NotificationChannel(
                BG_CHANNEL_ID,
                "Background Message Sync",
                NotificationManager.IMPORTANCE_LOW
            );
            ch.setShowBadge(false);
            ch.setSound(null, null);
            nm.createNotificationChannel(ch);
        }
    }

    private Notification buildForegroundNotification() {
        Notification.Builder builder = Build.VERSION.SDK_INT >= 26
            ? new Notification.Builder(this, BG_CHANNEL_ID)
            : new Notification.Builder(this);

        builder
            .setSmallIcon(android.R.drawable.stat_notify_chat)
            .setColor(0xFFE5192B)
            .setContentTitle("OnyxHub")
            .setContentText("Connected in background to receive messages")
            .setOngoing(true);

        PendingIntent pi = buildLaunchPendingIntent(this);
        if (pi != null) {
            builder.setContentIntent(pi);
        }
        return builder.build();
    }

    @Override
    public void onTaskRemoved(Intent rootIntent) {
        if (isEnabled(this)) {
            scheduleRestartIfEnabled(this, 1500L);
        }
        super.onTaskRemoved(rootIntent);
    }

    @Override
    public void onTimeout(int startId) {
        mTimedOut = true;
        sRunning = false;
        stopSelf();
    }

    // Android 15 (API 35+) dataSync / remoteMessaging foreground-service timeout callback.
    public void onTimeout(int startId, int fgsType) {
        mTimedOut = true;
        sRunning = false;
        stopSelf();
    }

    @Override
    public void onDestroy() {
        sRunning = false;
        try {
            if (Build.VERSION.SDK_INT >= 24) {
                stopForeground(STOP_FOREGROUND_REMOVE);
            } else {
                stopForeground(true);
            }
        } catch (Throwable ignored) {
        }
        if (isEnabled(this) && !mTimedOut && !mStartFailed) {
            scheduleRestartIfEnabled(this, 3000L);
        }
        super.onDestroy();
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }
}
