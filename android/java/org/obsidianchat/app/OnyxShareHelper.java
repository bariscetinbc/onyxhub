package org.obsidianchat.app;

import android.app.Activity;
import android.content.ContentResolver;
import android.content.Intent;
import android.net.Uri;
import android.webkit.MimeTypeMap;

import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStream;

public final class OnyxShareHelper {
    private static final long MAX_SHARE_BYTES = 64L * 1024L * 1024L;

    public static String[] consumePendingShare(Activity activity) {
        if (activity == null) {
            return null;
        }
        Intent intent = activity.getIntent();
        if (intent == null || !Intent.ACTION_SEND.equals(intent.getAction())) {
            return null;
        }

        String text = intent.getStringExtra(Intent.EXTRA_TEXT);
        @SuppressWarnings("deprecation")
        Uri stream = intent.getParcelableExtra(Intent.EXTRA_STREAM);
        String savedPath = "";

        if (stream != null) {
            savedPath = copyExternalContentUriToInbox(activity, stream, intent.getType());
        }

        intent.setAction(null);
        intent.removeExtra(Intent.EXTRA_TEXT);
        intent.removeExtra(Intent.EXTRA_STREAM);
        activity.setIntent(intent);

        String safeText = text != null ? text : "";
        if (safeText.isEmpty() && savedPath.isEmpty()) {
            return null;
        }
        return new String[]{safeText, savedPath};
    }

    public static String copyExternalContentUriToInbox(Activity activity, Uri uri, String intentMime) {
        if (activity == null || uri == null) {
            return "";
        }
        String scheme = uri.getScheme();
        if (scheme == null || !"content".equalsIgnoreCase(scheme)) {
            return "";
        }
        String authority = uri.getAuthority();
        if (authority != null
            && (authority.equalsIgnoreCase(activity.getPackageName() + ".fileprovider")
                || authority.equalsIgnoreCase("org.obsidianchat.app.fileprovider"))) {
            return "";
        }
        return copyStreamToInbox(activity, uri, intentMime);
    }

    private static String copyStreamToInbox(Activity activity, Uri uri, String intentMime) {
        ContentResolver resolver = activity.getContentResolver();
        String mime = resolver.getType(uri);
        if (mime == null || mime.isEmpty()) {
            mime = intentMime;
        }
        String ext = mime != null ? MimeTypeMap.getSingleton().getExtensionFromMimeType(mime) : null;
        if (ext == null || ext.isEmpty()) {
            ext = (mime != null && mime.startsWith("image/")) ? "jpg" : "bin";
        }

        File dir = new File(activity.getFilesDir(), "shared_inbox");
        if (!dir.exists() && !dir.mkdirs()) {
            return "";
        }
        File out = new File(dir, "share_" + System.currentTimeMillis() + "." + ext);
        byte[] buf = new byte[16384];
        long total = 0;

        try (InputStream in = resolver.openInputStream(uri);
             FileOutputStream fos = new FileOutputStream(out)) {
            if (in == null) {
                return "";
            }
            int n;
            while ((n = in.read(buf)) > 0) {
                total += n;
                if (total > MAX_SHARE_BYTES) {
                    out.delete();
                    return "";
                }
                fos.write(buf, 0, n);
            }
            fos.flush();
            return out.getAbsolutePath();
        } catch (Throwable ignored) {
            out.delete();
            return "";
        }
    }
}
