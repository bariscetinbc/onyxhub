package org.obsidianchat.app;

import android.app.Activity;
import android.content.Context;
import android.content.DialogInterface;
import android.content.pm.PackageManager;
import android.hardware.biometrics.BiometricManager;
import android.hardware.biometrics.BiometricPrompt;
import android.os.Build;
import android.os.CancellationSignal;

public final class OnyxBiometricHelper {
    private static final Object LOCK = new Object();
    private static CancellationSignal activeSignal;

    private static native void nativeOnBiometricSuccess();

    public static boolean isAvailable(Context ctx) {
        if (ctx == null || Build.VERSION.SDK_INT < 28) {
            return false;
        }
        try {
            if (Build.VERSION.SDK_INT >= 30) {
                return Api30Impl.isAvailable(ctx);
            }
            if (Build.VERSION.SDK_INT >= 29) {
                return Api29Impl.isAvailable(ctx);
            }
            return ctx.getPackageManager().hasSystemFeature(PackageManager.FEATURE_FINGERPRINT);
        } catch (Throwable ignored) {
            return false;
        }
    }

    public static void cancel() {
        synchronized (LOCK) {
            if (activeSignal != null) {
                try {
                    activeSignal.cancel();
                } catch (Throwable ignored) {
                }
                activeSignal = null;
            }
        }
    }

    public static void authenticate(final Activity activity) {
        if (activity == null || Build.VERSION.SDK_INT < 28) {
            return;
        }
        activity.runOnUiThread(new Runnable() {
            @Override
            public void run() {
                if (activity.isFinishing() || (Build.VERSION.SDK_INT >= 17 && activity.isDestroyed())) {
                    return;
                }
                try {
                    cancel();
                    final CancellationSignal signal = new CancellationSignal();
                    synchronized (LOCK) {
                        activeSignal = signal;
                    }
                    Api28Impl.authenticate(activity, signal);
                } catch (Throwable ignored) {
                }
            }
        });
    }

    private static final class Api28Impl {
        static void authenticate(Activity activity, final CancellationSignal signal) {
            BiometricPrompt.Builder builder = new BiometricPrompt.Builder(activity)
                .setTitle("Unlock OnyxHub")
                .setSubtitle("Verify your fingerprint, face, or device PIN");

            if (Build.VERSION.SDK_INT >= 30) {
                Api30Impl.applyAllowedAuthenticators(builder);
            } else if (Build.VERSION.SDK_INT == 29) {
                Api29Impl.applyDeviceCredentialAllowed(builder);
            } else {
                builder.setNegativeButton(
                    "Use Passcode",
                    activity.getMainExecutor(),
                    new DialogInterface.OnClickListener() {
                        @Override
                        public void onClick(DialogInterface dialog, int which) {
                            clearSignal(signal);
                        }
                    }
                );
            }

            BiometricPrompt prompt = builder.build();
            prompt.authenticate(
                signal,
                activity.getMainExecutor(),
                new BiometricPrompt.AuthenticationCallback() {
                    @Override
                    public void onAuthenticationSucceeded(BiometricPrompt.AuthenticationResult result) {
                        clearSignal(signal);
                        try {
                            System.loadLibrary("obsidian_chat");
                            nativeOnBiometricSuccess();
                        } catch (Throwable ignored) {
                        }
                    }

                    @Override
                    public void onAuthenticationError(int errorCode, CharSequence errString) {
                        clearSignal(signal);
                    }

                    @Override
                    public void onAuthenticationFailed() {
                        // Prompt remains open for retry; keep signal intact.
                    }
                }
            );
        }

        private static void clearSignal(CancellationSignal signal) {
            synchronized (LOCK) {
                if (activeSignal == signal) {
                    activeSignal = null;
                }
            }
        }
    }

    private static final class Api29Impl {
        static boolean isAvailable(Context ctx) {
            BiometricManager bm = (BiometricManager) ctx.getSystemService(Context.BIOMETRIC_SERVICE);
            return bm != null && bm.canAuthenticate() == BiometricManager.BIOMETRIC_SUCCESS;
        }

        @SuppressWarnings("deprecation")
        static void applyDeviceCredentialAllowed(BiometricPrompt.Builder builder) {
            builder.setDeviceCredentialAllowed(true);
        }
    }

    private static final class Api30Impl {
        static boolean isAvailable(Context ctx) {
            BiometricManager bm = (BiometricManager) ctx.getSystemService(Context.BIOMETRIC_SERVICE);
            if (bm == null) {
                return false;
            }
            int res = bm.canAuthenticate(
                BiometricManager.Authenticators.BIOMETRIC_STRONG
                    | BiometricManager.Authenticators.DEVICE_CREDENTIAL
            );
            return res == BiometricManager.BIOMETRIC_SUCCESS;
        }

        static void applyAllowedAuthenticators(BiometricPrompt.Builder builder) {
            builder.setAllowedAuthenticators(
                BiometricManager.Authenticators.BIOMETRIC_STRONG
                    | BiometricManager.Authenticators.DEVICE_CREDENTIAL
            );
        }
    }
}
