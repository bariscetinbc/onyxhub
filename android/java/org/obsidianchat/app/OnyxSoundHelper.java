package org.obsidianchat.app;

import android.content.Context;
import android.media.AudioAttributes;
import android.media.AudioFormat;
import android.media.AudioManager;
import android.media.AudioTrack;
import android.os.Build;

import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.ThreadFactory;

/** Short, soft "message sent" pop played with AudioTrack (no sound files needed). */
public final class OnyxSoundHelper {
    private static final int SAMPLE_RATE = 22050;
    private static short[] sSendPcm;
    private static short[] sIncomingPcm;
    private static volatile long sLastIncomingMs = 0L;

    private static final ExecutorService EXECUTOR = Executors.newSingleThreadExecutor(new ThreadFactory() {
        @Override
        public Thread newThread(Runnable r) {
            Thread t = new Thread(r, "onyxhub-sound");
            t.setDaemon(true);
            return t;
        }
    });

    private OnyxSoundHelper() {
    }

    public static void playSendSound(Context ctx) {
        if (ctx == null) {
            return;
        }
        final Context appCtx = ctx.getApplicationContext();
        try {
            EXECUTOR.execute(new Runnable() {
                @Override
                public void run() {
                    if (!ringerAllowsSound(appCtx)) {
                        return;
                    }
                    playPcm(sendPcm());
                }
            });
        } catch (Throwable ignored) {
        }
    }

    public static void playIncomingSound(Context ctx) {
        if (ctx == null) {
            return;
        }
        long now = System.currentTimeMillis();
        if (now - sLastIncomingMs < 200L) {
            return;
        }
        sLastIncomingMs = now;
        final Context appCtx = ctx.getApplicationContext();
        try {
            EXECUTOR.execute(new Runnable() {
                @Override
                public void run() {
                    if (!ringerAllowsSound(appCtx)) {
                        return;
                    }
                    playPcm(incomingPcm());
                }
            });
        } catch (Throwable ignored) {
        }
    }

    private static boolean ringerAllowsSound(Context ctx) {
        try {
            AudioManager am = (AudioManager) ctx.getSystemService(Context.AUDIO_SERVICE);
            return am == null || am.getRingerMode() == AudioManager.RINGER_MODE_NORMAL;
        } catch (Throwable ignored) {
            return true;
        }
    }

    private static synchronized short[] sendPcm() {
        if (sSendPcm != null) {
            return sSendPcm;
        }
        int n = (int) (SAMPLE_RATE * 0.085);
        short[] pcm = new short[n];
        double phase = 0.0;
        for (int i = 0; i < n; i++) {
            double t = (double) i / n;
            double freq = 520.0 + (940.0 - 520.0) * Math.sqrt(t);
            phase += 2.0 * Math.PI * freq / SAMPLE_RATE;
            double attack = Math.min(1.0, i / (SAMPLE_RATE * 0.006));
            double decay = Math.exp(-5.0 * t);
            double v = Math.sin(phase) * attack * decay * 0.35;
            pcm[i] = (short) (v * Short.MAX_VALUE);
        }
        sSendPcm = pcm;
        return pcm;
    }

    private static synchronized short[] incomingPcm() {
        if (sIncomingPcm != null) {
            return sIncomingPcm;
        }
        int n = (int) (SAMPLE_RATE * 0.120);
        short[] pcm = new short[n];
        double phase = 0.0;
        for (int i = 0; i < n; i++) {
            double t = (double) i / n;
            double freq = t < 0.45 ? 660.0 : 880.0;
            phase += 2.0 * Math.PI * freq / SAMPLE_RATE;
            double attack = Math.min(1.0, i / (SAMPLE_RATE * 0.008));
            double decay = Math.exp(-4.5 * t);
            double v = Math.sin(phase) * attack * decay * 0.28;
            pcm[i] = (short) (v * Short.MAX_VALUE);
        }
        sIncomingPcm = pcm;
        return pcm;
    }

    @SuppressWarnings("deprecation")
    private static void playPcm(short[] pcm) {
        AudioTrack track = null;
        try {
            int bytes = pcm.length * 2;
            if (Build.VERSION.SDK_INT >= 26) {
                track = new AudioTrack.Builder()
                    .setAudioAttributes(new AudioAttributes.Builder()
                        .setUsage(AudioAttributes.USAGE_ASSISTANCE_SONIFICATION)
                        .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
                        .build())
                    .setAudioFormat(new AudioFormat.Builder()
                        .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                        .setSampleRate(SAMPLE_RATE)
                        .setChannelMask(AudioFormat.CHANNEL_OUT_MONO)
                        .build())
                    .setTransferMode(AudioTrack.MODE_STATIC)
                    .setBufferSizeInBytes(bytes)
                    .build();
            } else {
                track = new AudioTrack(
                    AudioManager.STREAM_NOTIFICATION,
                    SAMPLE_RATE,
                    AudioFormat.CHANNEL_OUT_MONO,
                    AudioFormat.ENCODING_PCM_16BIT,
                    bytes,
                    AudioTrack.MODE_STATIC
                );
            }
            if (track == null || track.getState() != AudioTrack.STATE_INITIALIZED) {
                return;
            }
            track.write(pcm, 0, pcm.length);
            track.play();
            long ms = (pcm.length * 1000L) / SAMPLE_RATE + 60L;
            Thread.sleep(ms);
        } catch (Throwable ignored) {
        } finally {
            if (track != null) {
                try {
                    track.stop();
                } catch (Throwable ignored) {
                }
                try {
                    track.release();
                } catch (Throwable ignored) {
                }
            }
        }
    }
}
