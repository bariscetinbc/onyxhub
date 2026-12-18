package org.obsidianchat.app;

import android.content.ClipData;
import android.content.ContentProvider;
import android.content.ContentValues;
import android.content.Context;
import android.content.Intent;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.Build;
import android.os.ParcelFileDescriptor;
import android.provider.OpenableColumns;
import android.provider.Settings;

import java.io.File;
import java.io.FileNotFoundException;
import java.io.IOException;
import java.util.List;

public final class OnyxFileProvider extends ContentProvider {
    private static final String AUTHORITY = "org.obsidianchat.app.fileprovider";

    public static String getUpdatesDir(Context ctx) {
        if (ctx == null) {
            return "";
        }
        File dir = new File(ctx.getCacheDir(), "updates");
        if (!dir.exists()) {
            dir.mkdirs();
        }
        return dir.getAbsolutePath();
    }

    public static boolean installApk(Context ctx, String apkPath) {
        if (ctx == null || apkPath == null || apkPath.isEmpty()) {
            return false;
        }
        if (Build.VERSION.SDK_INT >= 26 && !ctx.getPackageManager().canRequestPackageInstalls()) {
            try {
                Intent permIntent = new Intent(
                    Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                    Uri.parse("package:" + ctx.getPackageName())
                );
                permIntent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
                ctx.startActivity(permIntent);
            } catch (Throwable ignored) {
            }
            return false;
        }
        try {
            File file = new File(apkPath).getCanonicalFile();
            File updatesDir = new File(ctx.getCacheDir(), "updates").getCanonicalFile();
            String prefix = updatesDir.getPath() + File.separator;
            if (!file.getPath().startsWith(prefix) || !file.isFile()) {
                return false;
            }
            Uri contentUri = Uri.parse("content://" + AUTHORITY + "/updates/" + Uri.encode(file.getName()));
            Intent intent = new Intent(Intent.ACTION_VIEW);
            intent.setDataAndType(contentUri, "application/vnd.android.package-archive");
            intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_GRANT_READ_URI_PERMISSION);
            ctx.startActivity(intent);
            return true;
        } catch (Throwable ignored) {
            return false;
        }
    }

    public static boolean openFileWithChooser(Context ctx, String path, String mime) {
        if (ctx == null || path == null || path.isEmpty()) {
            return false;
        }
        try {
            File file = new File(path).getCanonicalFile();
            if (!file.isFile()) {
                return false;
            }
            Uri contentUri = buildContentUriForFile(ctx, file);
            if (contentUri == null) {
                return false;
            }
            String safeMime = (mime != null && !mime.isEmpty()) ? mime : guessMimeForName(file.getName());
            Intent viewIntent = new Intent(Intent.ACTION_VIEW);
            viewIntent.setDataAndType(contentUri, safeMime);
            viewIntent.setClipData(ClipData.newRawUri("", contentUri));
            viewIntent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_ACTIVITY_NEW_TASK);
            Intent chooser = Intent.createChooser(viewIntent, file.getName());
            chooser.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_GRANT_READ_URI_PERMISSION);
            ctx.startActivity(chooser);
            return true;
        } catch (Throwable ignored) {
            return false;
        }
    }

    private static boolean isAllowedFilesSubpath(File filesRoot, File canonicalFile) throws IOException {
        String filePath = canonicalFile.getPath();
        String[] allowedDirs = new String[]{
            "obsidian-chat" + File.separator + "media_cache",
            "obsidian-chat" + File.separator + "voice_recordings",
            "obsidian-chat" + File.separator + "downloads",
            "shared_inbox"
        };
        for (String sub : allowedDirs) {
            File base = new File(filesRoot, sub).getCanonicalFile();
            String prefix = base.getPath() + File.separator;
            if (filePath.startsWith(prefix)) {
                return true;
            }
        }
        return false;
    }

    private static Uri buildContentUriForFile(Context ctx, File canonicalFile) throws IOException {
        File filesRoot = ctx.getFilesDir().getCanonicalFile();
        File cacheRoot = ctx.getCacheDir().getCanonicalFile();
        String filePath = canonicalFile.getPath();

        String rootTag = null;
        String rootPrefix = null;
        String filesPrefix = filesRoot.getPath() + File.separator;
        String cachePrefix = cacheRoot.getPath() + File.separator;
        if (filePath.startsWith(filesPrefix)) {
            if (!isAllowedFilesSubpath(filesRoot, canonicalFile)) {
                return null;
            }
            rootTag = "files";
            rootPrefix = filesPrefix;
        } else if (filePath.startsWith(cachePrefix)) {
            rootTag = "cache";
            rootPrefix = cachePrefix;
        }
        if (rootTag == null || rootPrefix == null) {
            return null;
        }
        String rel = filePath.substring(rootPrefix.length());
        String[] parts = rel.split(java.util.regex.Pattern.quote(File.separator));
        Uri.Builder b = new Uri.Builder()
            .scheme("content")
            .authority(AUTHORITY)
            .appendPath(rootTag);
        for (String part : parts) {
            if (!part.isEmpty()) {
                b.appendPath(part);
            }
        }
        return b.build();
    }

    private static File resolveAllowedFile(Context ctx, Uri uri) throws FileNotFoundException {
        if (ctx == null || uri == null) {
            throw new FileNotFoundException("Missing context or URI");
        }
        List<String> segs = uri.getPathSegments();
        if (segs == null || segs.isEmpty()) {
            throw new FileNotFoundException("Missing path");
        }
        try {
            File baseDir;
            int startIdx;
            String first = segs.get(0);
            if ("updates".equals(first) && segs.size() >= 2) {
                baseDir = new File(ctx.getCacheDir(), "updates").getCanonicalFile();
                startIdx = 1;
            } else if ("files".equals(first) && segs.size() >= 2) {
                baseDir = ctx.getFilesDir().getCanonicalFile();
                startIdx = 1;
            } else if ("cache".equals(first) && segs.size() >= 2) {
                baseDir = ctx.getCacheDir().getCanonicalFile();
                startIdx = 1;
            } else {
                baseDir = new File(ctx.getCacheDir(), "updates").getCanonicalFile();
                startIdx = 0;
            }

            File target = baseDir;
            for (int i = startIdx; i < segs.size(); i++) {
                String s = segs.get(i);
                if (s == null || s.isEmpty() || ".".equals(s) || "..".equals(s)) {
                    throw new FileNotFoundException("Invalid segment");
                }
                target = new File(target, s);
            }
            target = target.getCanonicalFile();
            String prefix = baseDir.getPath() + File.separator;
            if (!target.getPath().startsWith(prefix) || !target.isFile()) {
                throw new FileNotFoundException("File outside allowed directory");
            }
            if ("files".equals(first) && !isAllowedFilesSubpath(baseDir, target)) {
                throw new FileNotFoundException("Private file access denied");
            }
            return target;
        } catch (IOException e) {
            throw new FileNotFoundException(e.getMessage());
        }
    }

    private static String guessMimeForName(String name) {
        String lower = name != null ? name.toLowerCase() : "";
        if (lower.endsWith(".png")) return "image/png";
        if (lower.endsWith(".jpg") || lower.endsWith(".jpeg")) return "image/jpeg";
        if (lower.endsWith(".webp")) return "image/webp";
        if (lower.endsWith(".gif")) return "image/gif";
        if (lower.endsWith(".mp4") || lower.endsWith(".m4v")) return "video/mp4";
        if (lower.endsWith(".webm")) return "video/webm";
        if (lower.endsWith(".mkv")) return "video/x-matroska";
        if (lower.endsWith(".mov")) return "video/quicktime";
        if (lower.endsWith(".3gp")) return "video/3gpp";
        if (lower.endsWith(".mp3")) return "audio/mpeg";
        if (lower.endsWith(".ogg") || lower.endsWith(".opus")) return "audio/ogg";
        if (lower.endsWith(".m4a") || lower.endsWith(".aac")) return "audio/mp4";
        if (lower.endsWith(".wav")) return "audio/wav";
        if (lower.endsWith(".pdf")) return "application/pdf";
        if (lower.endsWith(".txt") || lower.endsWith(".md") || lower.endsWith(".json")) return "text/plain";
        return "application/octet-stream";
    }

    @Override
    public boolean onCreate() {
        return true;
    }

    @Override
    public ParcelFileDescriptor openFile(Uri uri, String mode) throws FileNotFoundException {
        File target = resolveAllowedFile(getContext(), uri);
        return ParcelFileDescriptor.open(target, ParcelFileDescriptor.MODE_READ_ONLY);
    }

    @Override
    public String getType(Uri uri) {
        if (uri == null) {
            return "application/octet-stream";
        }
        return guessMimeForName(uri.getLastPathSegment());
    }

    @Override
    public Cursor query(Uri uri, String[] projection, String selection, String[] selectionArgs, String sortOrder) {
        File target;
        try {
            target = resolveAllowedFile(getContext(), uri);
        } catch (FileNotFoundException e) {
            return null;
        }
        String[] cols = (projection != null && projection.length > 0)
            ? projection
            : new String[]{OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE};
        String[] outCols = new String[cols.length];
        Object[] outVals = new Object[cols.length];
        for (int i = 0; i < cols.length; i++) {
            String col = cols[i] != null ? cols[i] : "";
            outCols[i] = col;
            if (OpenableColumns.DISPLAY_NAME.equals(col)) {
                outVals[i] = target.getName();
            } else if (OpenableColumns.SIZE.equals(col)) {
                outVals[i] = target.length();
            } else {
                outVals[i] = null;
            }
        }
        MatrixCursor cursor = new MatrixCursor(outCols, 1);
        cursor.addRow(outVals);
        return cursor;
    }

    @Override
    public Uri insert(Uri uri, ContentValues values) {
        return null;
    }

    @Override
    public int delete(Uri uri, String selection, String[] selectionArgs) {
        return 0;
    }

    @Override
    public int update(Uri uri, ContentValues values, String selection, String[] selectionArgs) {
        return 0;
    }
}
