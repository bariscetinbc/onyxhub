package org.obsidianchat.app;

import android.app.Activity;
import android.content.Context;
import android.content.Intent;
import android.graphics.Bitmap;
import android.graphics.PixelFormat;
import android.net.Uri;
import android.os.Build;
import android.os.IBinder;
import android.os.Message;
import android.view.Gravity;
import android.view.KeyEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowManager;
import android.view.inputmethod.InputMethodManager;
import android.webkit.CookieManager;
import android.webkit.PermissionRequest;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceError;
import android.webkit.WebResourceRequest;
import android.webkit.WebSettings;
import android.webkit.WebStorage;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.FrameLayout;
import java.lang.ref.WeakReference;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.IdentityHashMap;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

public final class OnyxWebViewHost {
    private static final int NAV_BACK = 0;
    private static final int NAV_FORWARD = 1;
    private static final int NAV_RELOAD = 2;
    private static final int NAV_LOAD_URL = 3;
    private static final int NAV_CLOSE = 4;

    private static final String DEFAULT_CHROME_VER = "Chrome/136.0.0.0";
    private static final String LOCAL_RECOVERY_BASE_URL = "https://onyxhub.local/recovery";
    private static final String LOCAL_RESET_CACHE_URL = "https://onyxhub.local/reset-cache";
    private static final Pattern CHROME_VER_RE = Pattern.compile("Chrome/[\\d.]+");

    private static final HashMap<Long, WebView> WEB_VIEWS = new HashMap<Long, WebView>();
    private static final HashMap<Long, String> INITIAL_URLS = new HashMap<Long, String>();
    private static final HashMap<Long, Integer> ERROR_RETRIES = new HashMap<Long, Integer>();
    private static final IdentityHashMap<WebView, Boolean> PAGE_HAD_ERROR =
        new IdentityHashMap<WebView, Boolean>();
    private static final ArrayList<WebView> POPUPS = new ArrayList<WebView>();
    private static OnyxWebContainer container;
    private static boolean containerAttached = false;
    private static long activeAccountId = -1L;
    private static long popupOwnerAccountId = -1L;
    private static long syncGeneration = 0L;
    private static volatile boolean sWebViewInitialized = false;

    private OnyxWebViewHost() {
    }

    public static void clearSessionData() {
        if (!sWebViewInitialized) {
            return;
        }
        try {
            CookieManager cm = CookieManager.getInstance();
            if (cm != null) {
                cm.removeAllCookies(null);
                cm.flush();
            }
        } catch (Throwable ignored) {
        }
        try {
            WebStorage ws = WebStorage.getInstance();
            if (ws != null) {
                ws.deleteAllData();
            }
        } catch (Throwable ignored) {
        }
    }

    public static void flushCookies() {
        if (!sWebViewInitialized) {
            return;
        }
        try {
            CookieManager cm = CookieManager.getInstance();
            if (cm != null) {
                cm.flush();
            }
        } catch (Throwable ignored) {
        }
    }

    public static void onHostPause() {
        if (!sWebViewInitialized || (WEB_VIEWS.isEmpty() && POPUPS.isEmpty())) {
            return;
        }
        for (WebView wv : WEB_VIEWS.values()) {
            try {
                wv.onPause();
            } catch (Throwable ignored) {
            }
        }
        for (WebView popup : POPUPS) {
            try {
                popup.onPause();
            } catch (Throwable ignored) {
            }
        }
    }

    public static void onHostResume() {
        if (!sWebViewInitialized || (WEB_VIEWS.isEmpty() && POPUPS.isEmpty())) {
            return;
        }
        for (WebView wv : WEB_VIEWS.values()) {
            try {
                wv.onResume();
            } catch (Throwable ignored) {
            }
        }
        for (WebView popup : POPUPS) {
            try {
                popup.onResume();
            } catch (Throwable ignored) {
            }
        }
    }

    private static final class OnyxWebContainer extends FrameLayout {
        private final WeakReference<Activity> hostRef;

        OnyxWebContainer(Activity activity) {
            super(activity);
            this.hostRef = new WeakReference<Activity>(activity);
            setBackgroundColor(0xFF0A0C0F);
        }

        @Override
        @SuppressWarnings("deprecation")
        public boolean dispatchKeyEvent(KeyEvent event) {
            if (event != null
                && event.getKeyCode() == KeyEvent.KEYCODE_BACK
                && event.getAction() == KeyEvent.ACTION_UP) {
                if (!POPUPS.isEmpty()) {
                    WebView top = POPUPS.get(POPUPS.size() - 1);
                    if (top != null && top.canGoBack()) {
                        top.goBack();
                    } else if (top != null) {
                        closePopup(top);
                    }
                    return true;
                }
                WebView active = WEB_VIEWS.get(activeAccountId);
                if (active != null && active.canGoBack()) {
                    active.goBack();
                    return true;
                }
                Activity act = hostRef.get();
                if (act != null && !act.isFinishing() && !act.isDestroyed()) {
                    act.onBackPressed();
                    return true;
                }
            }
            return super.dispatchKeyEvent(event);
        }
    }

    private static String chooseUserAgent(String url, String defaultUa) {
        String chrome = DEFAULT_CHROME_VER;
        if (defaultUa != null) {
            Matcher m = CHROME_VER_RE.matcher(defaultUa);
            if (m.find()) {
                chrome = m.group();
            }
        }
        if (url != null) {
            String lower = url.toLowerCase();
            // Microsoft Teams web blocks mobile Chrome UA with an app-download wall;
            // keep desktop UA for Teams while serving mobile-friendly layouts for everything else.
            if (lower.contains("teams.cloud.microsoft")
                || lower.contains("teams.microsoft.com")
                || lower.contains("teams.live.com")) {
                return "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) "
                    + chrome
                    + " Safari/537.36";
            }
        }
        return "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) "
            + chrome
            + " Mobile Safari/537.36";
    }

    private static boolean isBlockedAppScheme(String lowerUrl) {
        return lowerUrl.startsWith("market://")
            || lowerUrl.startsWith("msteams://")
            || lowerUrl.startsWith("ms-teams://")
            || lowerUrl.startsWith("msteams-app://")
            || lowerUrl.startsWith("teams://")
            || lowerUrl.startsWith("ms-appx-web://")
            || lowerUrl.startsWith("microsoft-edge://")
            || lowerUrl.startsWith("edge://")
            || lowerUrl.startsWith("ms-officeapp://")
            || lowerUrl.startsWith("ms-word://")
            || lowerUrl.startsWith("ms-excel://")
            || lowerUrl.startsWith("ms-powerpoint://")
            || lowerUrl.startsWith("fb-messenger://")
            || lowerUrl.startsWith("fb://")
            || lowerUrl.startsWith("discord://")
            || lowerUrl.startsWith("slack://")
            || lowerUrl.startsWith("tg://")
            || lowerUrl.startsWith("instagram://");
    }

    private static boolean isTeamsScheme(String lowerUrl) {
        if (lowerUrl == null) {
            return false;
        }
        return lowerUrl.startsWith("msteams://")
            || lowerUrl.startsWith("ms-teams://")
            || lowerUrl.startsWith("msteams-app://")
            || lowerUrl.startsWith("teams://")
            || lowerUrl.startsWith("ms-appx-web://");
    }

    private static boolean isTeamsLauncherTrap(String lower) {
        if (lower == null) {
            return false;
        }
        return lower.contains("teams.microsoft.com/dl/launcher/")
            || lower.contains("teams.live.com/dl/launcher/")
            || lower.contains("teams.cloud.microsoft/dl/launcher/")
            || lower.contains("teams.microsoft.com/downloads")
            || lower.contains("teams.live.com/downloads")
            || lower.contains("teams.cloud.microsoft/downloads")
            || lower.contains("teams.microsoft.com/go")
            || lower.contains("teams.live.com/go")
            || lower.contains("aka.ms/getteams");
    }

    private static boolean isAuthOrTransientCallbackUrl(String lower) {
        if (lower == null) {
            return false;
        }
        return lower.contains("login.microsoftonline.com")
            || lower.contains("login.live.com")
            || lower.contains("login.microsoft.com")
            || lower.contains("/kmsi")
            || lower.contains("/oauth2/")
            || lower.contains("code=")
            || lower.contains("id_token=")
            || lower.contains("session_state=")
            || lower.startsWith("http://localhost")
            || lower.startsWith("https://localhost")
            || lower.startsWith("http://127.0.0.1")
            || lower.startsWith("https://127.0.0.1")
            || lower.contains("/dl/launcher/");
    }

    private static boolean isTeamsAppLoaded(String currentUrl) {
        if (currentUrl == null) {
            return false;
        }
        String lower = currentUrl.toLowerCase();
        return (lower.startsWith("https://teams.cloud.microsoft")
            || lower.startsWith("https://teams.live.com/v2"))
            && !isTeamsLauncherTrap(lower);
    }

    private static boolean isMicrosoftAuthOrTeamsUrl(String url) {
        if (url == null) {
            return false;
        }
        String lower = url.toLowerCase();
        return lower.contains("login.microsoftonline.com")
            || lower.contains("login.live.com")
            || lower.contains("login.microsoft.com")
            || lower.contains("teams.cloud.microsoft")
            || lower.contains("teams.microsoft.com")
            || lower.contains("teams.live.com");
    }

    private static boolean isCleartextMicrosoftUrl(String lower) {
        if (lower == null || !lower.startsWith("http://")) {
            return false;
        }
        return lower.contains("teams.cloud.microsoft")
            || lower.contains("teams.microsoft.com")
            || lower.contains("teams.live.com")
            || lower.contains("login.microsoftonline.com")
            || lower.contains("login.live.com")
            || lower.contains("login.microsoft.com")
            || lower.contains(".office.com")
            || lower.contains("://office.com");
    }

    private static void recoverWebViewToHome(
        long accountId,
        WebView view,
        boolean isPopup,
        String hintUrl
    ) {
        flushCookies();
        String homeUrl = resolveHomeUrl(accountId, hintUrl);
        if (isPopup) {
            closePopup(view);
            WebView owner = WEB_VIEWS.get(accountId);
            if (owner != null) {
                String cur = owner.getUrl();
                if (cur == null || !isTeamsAppLoaded(cur)) {
                    owner.loadUrl(homeUrl);
                }
            }
        } else if (view != null) {
            view.loadUrl(homeUrl);
        }
    }

    private static boolean isBlockedMessengerPackage(String pkg) {
        if (pkg == null) {
            return false;
        }
        return "com.microsoft.teams".equals(pkg)
            || "com.Slack".equals(pkg)
            || "com.discord".equals(pkg)
            || "com.facebook.orca".equals(pkg)
            || "com.instagram.android".equals(pkg);
    }

    private static boolean tryLaunchIntent(Activity activity, Intent intent) {
        if (activity == null || intent == null) {
            return false;
        }
        try {
            intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
            activity.startActivity(intent);
            return true;
        } catch (Throwable ignored) {
            return false;
        }
    }

    private static boolean handleOverrideUrl(
        Activity activity,
        long accountId,
        WebView view,
        WebResourceRequest request,
        boolean isPopup
    ) {
        if (request == null || request.getUrl() == null) {
            return false;
        }
        String u = request.getUrl().toString();
        String lower = u.toLowerCase();
        if (LOCAL_RESET_CACHE_URL.equals(lower)) {
            if (view != null) {
                view.clearCache(true);
                flushCookies();
                ERROR_RETRIES.put(accountId, 0);
                view.loadUrl(resolveHomeUrl(accountId, u));
            }
            return true;
        }
        if (lower.startsWith("http://")
            || lower.startsWith("https://")
            || lower.startsWith("about:")
            || lower.startsWith("blob:")
            || lower.startsWith("data:")
            || lower.startsWith("javascript:")) {
            if (request.isForMainFrame()
                && (lower.startsWith("http://localhost")
                    || lower.startsWith("https://localhost")
                    || lower.startsWith("http://127.0.0.1")
                    || lower.startsWith("https://127.0.0.1"))) {
                recoverWebViewToHome(accountId, view, isPopup, u);
                return true;
            }
            if (request.isForMainFrame() && lower.startsWith("http://")) {
                view.loadUrl("https://" + u.substring(7));
                return true;
            }
            if (isTeamsLauncherTrap(lower)) {
                recoverWebViewToHome(accountId, view, isPopup, u);
                return true;
            }
            return false;
        }
        if (lower.startsWith("intent://")) {
            try {
                Intent parsed = Intent.parseUri(u, Intent.URI_INTENT_SCHEME);
                parsed.setComponent(null);
                parsed.setSelector(null);
                parsed.addCategory(Intent.CATEGORY_BROWSABLE);
                parsed.setFlags(
                    parsed.getFlags()
                        & ~(Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_WRITE_URI_PERMISSION)
                );
                String pkg = parsed.getPackage();
                String dataStr = parsed.getDataString();
                String dataLower = dataStr != null ? dataStr.toLowerCase() : "";
                boolean targetsSelf = activity != null && activity.getPackageName().equals(pkg);
                boolean blocked = targetsSelf || isBlockedMessengerPackage(pkg) || isBlockedAppScheme(dataLower);
                if (!blocked && request.hasGesture()) {
                    if (tryLaunchIntent(activity, parsed)) {
                        if (isPopup && (view.getUrl() == null || "about:blank".equals(view.getUrl()))) {
                            closePopup(view);
                        }
                        return true;
                    }
                }
                String fallback = parsed.getStringExtra("browser_fallback_url");
                if (fallback != null) {
                    String fbLower = fallback.toLowerCase();
                    if (isTeamsLauncherTrap(fbLower)) {
                        recoverWebViewToHome(accountId, view, isPopup, fallback);
                        return true;
                    }
                    if (fbLower.startsWith("http://") || fbLower.startsWith("https://")) {
                        if (isCleartextMicrosoftUrl(fbLower)) {
                            fallback = "https://" + fallback.substring(7);
                        }
                        view.loadUrl(fallback);
                        return true;
                    }
                }
                if (("com.microsoft.teams".equals(pkg) || isTeamsScheme(dataLower) || request.isForMainFrame())
                    && !isTeamsAppLoaded(view.getUrl())) {
                    recoverWebViewToHome(accountId, view, isPopup, u);
                }
            } catch (Throwable ignored) {
                if (request.isForMainFrame() && !isTeamsAppLoaded(view.getUrl())) {
                    recoverWebViewToHome(accountId, view, isPopup, u);
                }
            }
            return true;
        }
        if (isBlockedAppScheme(lower)) {
            if (isTeamsScheme(lower) && request.isForMainFrame() && !isTeamsAppLoaded(view.getUrl())) {
                recoverWebViewToHome(accountId, view, isPopup, u);
            }
            return true;
        }
        if (lower.startsWith("urn:")) {
            if (request.isForMainFrame() && !isTeamsAppLoaded(view.getUrl())) {
                recoverWebViewToHome(accountId, view, isPopup, u);
            }
            return true;
        }
        // Let Microsoft Authenticator, Duo, Okta, otpauth, mailto, and tel links launch their own apps.
        boolean launched = false;
        if (request.isForMainFrame() || request.hasGesture()) {
            try {
                Intent ext = new Intent(Intent.ACTION_VIEW, Uri.parse(u));
                launched = tryLaunchIntent(activity, ext);
                if (isPopup && launched && (view.getUrl() == null || "about:blank".equals(view.getUrl()))) {
                    closePopup(view);
                }
            } catch (Throwable ignored) {
            }
        }
        if (!launched && request.isForMainFrame() && !isTeamsAppLoaded(view.getUrl())) {
            recoverWebViewToHome(accountId, view, isPopup, u);
        }
        return true;
    }

    private static WebChromeClient buildWebChromeClient(
        final Activity activity,
        final long accountId
    ) {
        return new WebChromeClient() {
            @Override
            public Bitmap getDefaultVideoPoster() {
                return Bitmap.createBitmap(1, 1, Bitmap.Config.ARGB_8888);
            }

            @Override
            public boolean onCreateWindow(
                WebView view,
                boolean isDialog,
                boolean isUserGesture,
                Message resultMsg
            ) {
                return openPopup(activity, accountId, view, resultMsg);
            }

            @Override
            public void onCloseWindow(WebView window) {
                closePopup(window);
            }

            @Override
            public void onPermissionRequest(PermissionRequest request) {
                if (request == null) {
                    return;
                }
                try {
                    Uri origin = request.getOrigin();
                    String scheme = origin != null && origin.getScheme() != null
                        ? origin.getScheme().toLowerCase()
                        : "";
                    String host = origin != null && origin.getHost() != null
                        ? origin.getHost().toLowerCase()
                        : "";
                    String initUrl = INITIAL_URLS.get(accountId);
                    String initHost = "";
                    if (initUrl != null && initUrl.toLowerCase().startsWith("https://")) {
                        Uri iu = Uri.parse(initUrl);
                        if (iu != null && iu.getHost() != null) {
                            initHost = iu.getHost().toLowerCase();
                        }
                    }
                    boolean trusted = "https".equals(scheme)
                        && !host.isEmpty()
                        && (host.equals(initHost)
                            || host.equals("teams.cloud.microsoft")
                            || host.equals("teams.live.com")
                            || host.endsWith(".teams.cloud.microsoft")
                            || host.endsWith(".teams.microsoft.com")
                            || host.equals("discord.com")
                            || host.endsWith(".discord.com")
                            || host.endsWith(".slack.com")
                            || host.endsWith(".telegram.org")
                            || host.endsWith(".messenger.com")
                            || host.endsWith(".instagram.com")
                            || host.equals("chat.google.com")
                            || host.endsWith(".element.io"));
                    if (trusted) {
                        request.grant(request.getResources());
                    } else {
                        request.deny();
                    }
                } catch (Throwable ignored) {
                }
            }
        };
    }

    private static void configureWebViewDefaults(WebView wv, String ua) {
        wv.setBackgroundColor(0xFF0A0C0F);
        wv.setFocusable(true);
        wv.setFocusableInTouchMode(true);
        WebSettings ws = wv.getSettings();
        if (ws != null) {
            ws.setJavaScriptEnabled(true);
            ws.setDomStorageEnabled(true);
            ws.setDatabaseEnabled(true);
            ws.setAllowFileAccess(false);
            ws.setAllowContentAccess(false);
            ws.setJavaScriptCanOpenWindowsAutomatically(true);
            ws.setSupportMultipleWindows(true);
            ws.setMediaPlaybackRequiresUserGesture(false);
            ws.setLoadWithOverviewMode(true);
            ws.setUseWideViewPort(true);
            ws.setSupportZoom(true);
            ws.setBuiltInZoomControls(true);
            ws.setDisplayZoomControls(false);
            ws.setCacheMode(WebSettings.LOAD_DEFAULT);
            ws.setMixedContentMode(WebSettings.MIXED_CONTENT_COMPATIBILITY_MODE);
            if (ua != null) {
                ws.setUserAgentString(ua);
            }
        }
        CookieManager cm = CookieManager.getInstance();
        if (cm != null) {
            cm.setAcceptCookie(true);
            cm.setAcceptThirdPartyCookies(wv, true);
        }
    }

    private static String resolveHomeUrl(long accountId, String failingUrl) {
        String init = INITIAL_URLS.get(accountId);
        if (init != null && !init.isEmpty()) {
            return init;
        }
        return "https://teams.cloud.microsoft/";
    }

    private static String escapeHtml(String s) {
        if (s == null) {
            return "";
        }
        StringBuilder sb = new StringBuilder(s.length());
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            switch (c) {
                case '&':
                    sb.append("&amp;");
                    break;
                case '<':
                    sb.append("&lt;");
                    break;
                case '>':
                    sb.append("&gt;");
                    break;
                case '"':
                    sb.append("&quot;");
                    break;
                case '\'':
                    sb.append("&#39;");
                    break;
                default:
                    sb.append(c);
                    break;
            }
        }
        return sb.toString();
    }

    private static void handleMainFrameError(
        final WebView view,
        final long accountId,
        final boolean isPopup,
        final String failingUrl,
        final int code,
        final String desc
    ) {
        final String homeUrl = resolveHomeUrl(accountId, failingUrl);
        final String failLower = failingUrl != null ? failingUrl.toLowerCase() : "";
        int retries = ERROR_RETRIES.containsKey(accountId) ? ERROR_RETRIES.get(accountId) : 0;

        if (isPopup) {
            if (code == WebViewClient.ERROR_UNSUPPORTED_SCHEME
                || code == WebViewClient.ERROR_REDIRECT_LOOP
                || isAuthOrTransientCallbackUrl(failLower)) {
                closePopup(view);
                flushCookies();
                WebView owner = WEB_VIEWS.get(accountId);
                if (owner != null) {
                    String cur = owner.getUrl();
                    if (cur == null || !isTeamsAppLoaded(cur)) {
                        owner.loadUrl(homeUrl);
                    }
                }
                return;
            }
        }

        final String retryTarget;
        if (failingUrl != null && failingUrl.startsWith("https://")) {
            retryTarget = failingUrl;
        } else if (failingUrl != null && failingUrl.startsWith("http://")) {
            retryTarget = "https://" + failingUrl.substring(7);
        } else {
            retryTarget = homeUrl;
        }

        if (retries < 2) {
            ERROR_RETRIES.put(accountId, retries + 1);
            flushCookies();
            if (code == WebViewClient.ERROR_REDIRECT_LOOP || retries >= 1) {
                view.clearCache(true);
            }
            final String recoveryTarget =
                (code == WebViewClient.ERROR_UNSUPPORTED_SCHEME
                    || code == WebViewClient.ERROR_REDIRECT_LOOP
                    || retries >= 1
                    || isAuthOrTransientCallbackUrl(failLower)
                    || isTeamsLauncherTrap(failLower)
                    || (!failLower.startsWith("https://") && !failLower.startsWith("http://")))
                    ? homeUrl
                    : retryTarget;
            String busyHtml = "<!doctype html><html><head><meta name='viewport' content='width=device-width,initial-scale=1'>"
                + "<style>body{margin:0;background:#0a0c0f;color:#e6edf3;font-family:sans-serif;"
                + "display:flex;align-items:center;justify-content:center;min-height:100vh;}"
                + ".box{text-align:center;color:#9fb0c0;font-size:15px;}</style></head>"
                + "<body><div class='box'>Completing sign-in…</div></body></html>";
            view.loadDataWithBaseURL(LOCAL_RECOVERY_BASE_URL, busyHtml, "text/html", "UTF-8", null);
            view.postDelayed(
                new Runnable() {
                    @Override
                    public void run() {
                        try {
                            PAGE_HAD_ERROR.remove(view);
                            view.loadUrl(recoveryTarget);
                        } catch (Throwable ignored) {
                        }
                    }
                },
                900L
            );
            return;
        }

        String safeDesc = escapeHtml(
            "Error " + code + ": " + ((desc != null && !desc.isEmpty()) ? desc : "Page load failed")
        );
        String safeUrl = escapeHtml(failingUrl != null ? failingUrl : "");
        String safeRetry = escapeHtml(retryTarget);
        String safeHome = escapeHtml(homeUrl);
        String html = "<!doctype html><html><head><meta name='viewport' content='width=device-width,initial-scale=1'>"
            + "<style>"
            + "body{margin:0;background:#0a0c0f;color:#e6edf3;font-family:sans-serif;display:flex;align-items:center;justify-content:center;min-height:100vh;padding:20px;box-sizing:border-box;}"
            + ".card{max-width:420px;width:100%;background:#12171d;border:1px solid #26303d;border-radius:14px;padding:22px;box-sizing:border-box;}"
            + "h2{margin:0 0 8px 0;font-size:18px;color:#ffffff;}"
            + "p{margin:0 0 10px 0;font-size:13px;line-height:1.45;color:#9fb0c0;word-break:break-word;}"
            + ".url{font-size:11px;color:#6e8091;}"
            + ".row{display:flex;gap:10px;margin-top:16px;flex-wrap:wrap;}"
            + "a{display:inline-block;padding:10px 16px;border-radius:8px;text-decoration:none;font-size:14px;font-weight:600;}"
            + ".primary{background:#00a884;color:#041b15;}"
            + ".secondary{background:#1d2630;color:#e6edf3;border:1px solid #2e3b49;}"
            + "</style></head><body><div class='card'>"
            + "<h2>Could not load web page</h2>"
            + "<p>" + safeDesc + "</p>"
            + "<p class='url'>" + safeUrl + "</p>"
            + "<div class='row'>"
            + "<a class='primary' href='" + safeHome + "'>Open Home</a>"
            + "<a class='secondary' href='" + safeRetry + "'>Reload</a>"
            + "<a class='secondary' href='" + LOCAL_RESET_CACHE_URL + "'>Clear Cache &amp; Retry</a>"
            + "</div></div></body></html>";
        view.loadDataWithBaseURL(LOCAL_RECOVERY_BASE_URL, html, "text/html", "UTF-8", null);
    }

    private static boolean openPopup(
        final Activity activity,
        final long accountId,
        WebView parent,
        Message resultMsg
    ) {
        if (container == null || resultMsg == null) {
            return false;
        }
        if (!(resultMsg.obj instanceof WebView.WebViewTransport)) {
            return false;
        }
        WebView.WebViewTransport transport = (WebView.WebViewTransport) resultMsg.obj;
        String parentUa = parent != null && parent.getSettings() != null
            ? parent.getSettings().getUserAgentString()
            : null;
        sWebViewInitialized = true;
        final WebView popup = new WebView(activity);
        configureWebViewDefaults(popup, parentUa);
        popup.setWebChromeClient(buildWebChromeClient(activity, accountId));
        popup.setWebViewClient(new WebViewClient() {
            @Override
            public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
                return handleOverrideUrl(activity, accountId, view, request, true);
            }

            @Override
            public void onPageStarted(WebView view, String url, Bitmap favicon) {
                super.onPageStarted(view, url, favicon);
                PAGE_HAD_ERROR.remove(view);
                if (url != null) {
                    if (isMicrosoftAuthOrTeamsUrl(url)) {
                        flushCookies();
                    }
                    if (isTeamsLauncherTrap(url.toLowerCase())) {
                        view.stopLoading();
                        recoverWebViewToHome(accountId, view, true, url);
                        return;
                    }
                }
                if (url != null
                    && (url.startsWith("https://") || url.startsWith("http://"))
                    && !url.startsWith("https://onyxhub.local/")
                    && view.getVisibility() != View.VISIBLE) {
                    view.setVisibility(View.VISIBLE);
                    view.requestFocus();
                }
            }

            @Override
            public void onPageFinished(WebView view, String url) {
                super.onPageFinished(view, url);
                flushCookies();
                if (!Boolean.TRUE.equals(PAGE_HAD_ERROR.get(view))
                    && url != null
                    && (url.startsWith("https://") || url.startsWith("http://"))
                    && !url.startsWith("https://onyxhub.local/")
                    && !url.startsWith("data:")) {
                    ERROR_RETRIES.put(accountId, 0);
                }
            }

            @Override
            public void onReceivedError(
                WebView view,
                WebResourceRequest request,
                WebResourceError error
            ) {
                if (Build.VERSION.SDK_INT >= 23 && request != null && request.isForMainFrame()) {
                    PAGE_HAD_ERROR.put(view, Boolean.TRUE);
                    int code = error != null ? error.getErrorCode() : WebViewClient.ERROR_UNKNOWN;
                    String desc = error != null && error.getDescription() != null
                        ? error.getDescription().toString()
                        : "";
                    String failUrl = request.getUrl() != null ? request.getUrl().toString() : "";
                    handleMainFrameError(view, accountId, true, failUrl, code, desc);
                }
            }

            @Override
            public boolean onRenderProcessGone(WebView view, RenderProcessGoneDetail detail) {
                PAGE_HAD_ERROR.remove(view);
                closePopup(view);
                return true;
            }
        });
        // Keep hidden until it opens an actual sign-in page so background scripting windows don't flash black.
        popup.setVisibility(View.INVISIBLE);
        container.addView(
            popup,
            new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT
            )
        );
        POPUPS.add(popup);
        popupOwnerAccountId = accountId;
        transport.setWebView(popup);
        resultMsg.sendToTarget();
        return true;
    }

    private static void closePopup(final WebView popup) {
        if (popup == null || !POPUPS.remove(popup)) {
            return;
        }
        PAGE_HAD_ERROR.remove(popup);
        if (POPUPS.isEmpty()) {
            popupOwnerAccountId = -1L;
        }
        if (container != null) {
            try {
                container.removeView(popup);
            } catch (Throwable ignored) {
            }
        }
        popup.post(new Runnable() {
            @Override
            public void run() {
                try {
                    popup.stopLoading();
                    popup.destroy();
                } catch (Throwable ignored) {
                }
            }
        });
    }

    private static void closeAllPopups() {
        popupOwnerAccountId = -1L;
        ArrayList<WebView> copy = new ArrayList<WebView>(POPUPS);
        for (WebView popup : copy) {
            closePopup(popup);
        }
    }

    private static WebView createWebView(
        final Activity activity,
        final long accountId,
        String initialUrl
    ) {
        sWebViewInitialized = true;
        WebView wv = new WebView(activity);
        String defaultUa = wv.getSettings() != null ? wv.getSettings().getUserAgentString() : null;
        configureWebViewDefaults(wv, chooseUserAgent(initialUrl, defaultUa));

        wv.setWebViewClient(new WebViewClient() {
            @Override
            public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
                return handleOverrideUrl(activity, accountId, view, request, false);
            }

            @Override
            public void onPageStarted(WebView view, String url, Bitmap favicon) {
                super.onPageStarted(view, url, favicon);
                PAGE_HAD_ERROR.remove(view);
                if (url != null) {
                    if (isMicrosoftAuthOrTeamsUrl(url)) {
                        flushCookies();
                    }
                    if (isTeamsLauncherTrap(url.toLowerCase())) {
                        view.stopLoading();
                        recoverWebViewToHome(accountId, view, false, url);
                    }
                }
            }

            @Override
            public void onPageFinished(WebView view, String url) {
                super.onPageFinished(view, url);
                flushCookies();
                if (!Boolean.TRUE.equals(PAGE_HAD_ERROR.get(view))
                    && url != null
                    && (url.startsWith("https://") || url.startsWith("http://"))
                    && !url.startsWith("https://onyxhub.local/")
                    && !url.startsWith("data:")) {
                    ERROR_RETRIES.put(accountId, 0);
                }
            }

            @Override
            public void onReceivedError(
                WebView view,
                WebResourceRequest request,
                WebResourceError error
            ) {
                if (Build.VERSION.SDK_INT >= 23 && request != null && request.isForMainFrame()) {
                    PAGE_HAD_ERROR.put(view, Boolean.TRUE);
                    int code = error != null ? error.getErrorCode() : WebViewClient.ERROR_UNKNOWN;
                    String desc = error != null && error.getDescription() != null
                        ? error.getDescription().toString()
                        : "";
                    String failUrl = request.getUrl() != null ? request.getUrl().toString() : "";
                    handleMainFrameError(view, accountId, false, failUrl, code, desc);
                }
            }

            @Override
            public boolean onRenderProcessGone(WebView view, RenderProcessGoneDetail detail) {
                PAGE_HAD_ERROR.remove(view);
                WEB_VIEWS.remove(accountId);
                boolean wasActive = (activeAccountId == accountId);
                if (wasActive) {
                    activeAccountId = -1L;
                }
                try {
                    ViewGroup parent = (ViewGroup) view.getParent();
                    if (parent != null) {
                        parent.removeView(view);
                    }
                    view.destroy();
                } catch (Throwable ignored) {
                }
                if (wasActive
                    && containerAttached
                    && container != null
                    && activity != null
                    && !activity.isFinishing()
                    && !activity.isDestroyed()) {
                    try {
                        String home = resolveHomeUrl(accountId, null);
                        WebView fresh = createWebView(activity, accountId, home);
                        WEB_VIEWS.put(accountId, fresh);
                        container.addView(
                            fresh,
                            0,
                            new FrameLayout.LayoutParams(
                                ViewGroup.LayoutParams.MATCH_PARENT,
                                ViewGroup.LayoutParams.MATCH_PARENT
                            )
                        );
                        activeAccountId = accountId;
                    } catch (Throwable ignored) {
                    }
                }
                return true;
            }
        });

        wv.setWebChromeClient(buildWebChromeClient(activity, accountId));

        if (initialUrl != null && !initialUrl.isEmpty()) {
            wv.loadUrl(initialUrl);
        }
        return wv;
    }

    public static void sync(
        final Activity activity,
        final long accountId,
        final String url,
        final int x,
        final int y,
        final int w,
        final int h
    ) {
        if (activity == null || activity.isFinishing() || activity.isDestroyed()) {
            return;
        }
        final long gen = ++syncGeneration;
        syncWithGen(activity, accountId, url, x, y, w, h, gen);
    }

    private static void syncWithGen(
        final Activity activity,
        final long accountId,
        final String url,
        final int x,
        final int y,
        final int w,
        final int h,
        final long expectedGen
    ) {
        if (activity == null
            || activity.isFinishing()
            || activity.isDestroyed()
            || expectedGen != syncGeneration) {
            return;
        }
        final View decor = activity.getWindow() != null ? activity.getWindow().getDecorView() : null;
        if (decor == null) {
            return;
        }
        IBinder token = decor.getWindowToken();
        if (token == null) {
            decor.post(new Runnable() {
                @Override
                public void run() {
                    syncWithGen(activity, accountId, url, x, y, w, h, expectedGen);
                }
            });
            return;
        }

        if (container != null && container.getContext() != activity) {
            Activity oldAct = (container.getContext() instanceof Activity)
                ? (Activity) container.getContext()
                : activity;
            closeAll(oldAct);
        }
        if (container == null) {
            container = new OnyxWebContainer(activity);
        }

        WebView wv = WEB_VIEWS.get(accountId);
        if (wv == null) {
            wv = createWebView(activity, accountId, url);
            WEB_VIEWS.put(accountId, wv);
            INITIAL_URLS.put(accountId, url != null ? url : "");
        } else if (url != null && !url.isEmpty()) {
            String prevUrl = INITIAL_URLS.get(accountId);
            if (prevUrl == null || !prevUrl.equals(url)) {
                INITIAL_URLS.put(accountId, url);
                wv.loadUrl(url);
            }
        }

        if (activeAccountId != accountId || wv.getParent() != container) {
            if (popupOwnerAccountId != -1L && popupOwnerAccountId != accountId) {
                closeAllPopups();
            }
            for (int i = container.getChildCount() - 1; i >= 0; i--) {
                View child = container.getChildAt(i);
                if (!POPUPS.contains(child)) {
                    container.removeViewAt(i);
                }
            }
            ViewGroup parent = (ViewGroup) wv.getParent();
            if (parent != null) {
                parent.removeView(wv);
            }
            container.addView(
                wv,
                0,
                new FrameLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT,
                    ViewGroup.LayoutParams.MATCH_PARENT
                )
            );
            activeAccountId = accountId;
        }

        WindowManager.LayoutParams lp = new WindowManager.LayoutParams(
            Math.max(1, w),
            Math.max(1, h),
            Math.max(0, x),
            Math.max(0, y),
            WindowManager.LayoutParams.TYPE_APPLICATION_PANEL,
            WindowManager.LayoutParams.FLAG_NOT_TOUCH_MODAL
                | WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN
                | WindowManager.LayoutParams.FLAG_LAYOUT_NO_LIMITS
                | WindowManager.LayoutParams.FLAG_HARDWARE_ACCELERATED,
            PixelFormat.OPAQUE
        );
        lp.gravity = Gravity.TOP | Gravity.START;
        lp.token = token;
        lp.softInputMode = WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE;

        WindowManager wm = activity.getWindowManager();
        if (wm == null) {
            return;
        }
        try {
            if (!containerAttached) {
                if (!OnyxMainActivity.isForeground()) {
                    return;
                }
                wm.addView(container, lp);
                containerAttached = true;
            } else {
                wm.updateViewLayout(container, lp);
            }
        } catch (Throwable ignored) {
        }
    }

    public static void hideAll(Activity activity) {
        syncGeneration += 1L;
        if (container != null && containerAttached && activity != null) {
            try {
                InputMethodManager imm =
                    (InputMethodManager) activity.getSystemService(Context.INPUT_METHOD_SERVICE);
                if (imm != null && container.getWindowToken() != null) {
                    imm.hideSoftInputFromWindow(container.getWindowToken(), 0);
                }
            } catch (Throwable ignored) {
            }
            WindowManager wm = activity.getWindowManager();
            if (wm != null) {
                try {
                    wm.removeViewImmediate(container);
                } catch (Throwable ignored) {
                }
            }
        }
        containerAttached = false;
        activeAccountId = -1L;
        flushCookies();
    }

    public static void navigate(Activity activity, long accountId, int action, String url) {
        WebView wv = WEB_VIEWS.get(accountId);
        if (action == NAV_CLOSE) {
            if (activeAccountId == accountId) {
                closeAllPopups();
                hideAll(activity);
            }
            INITIAL_URLS.remove(accountId);
            ERROR_RETRIES.remove(accountId);
            if (wv != null) {
                PAGE_HAD_ERROR.remove(wv);
                WEB_VIEWS.remove(accountId);
                try {
                    ViewGroup parent = (ViewGroup) wv.getParent();
                    if (parent != null) {
                        parent.removeView(wv);
                    }
                    wv.stopLoading();
                    wv.destroy();
                } catch (Throwable ignored) {
                }
            }
            return;
        }
        if (wv == null) {
            return;
        }
        switch (action) {
            case NAV_BACK:
                if (!POPUPS.isEmpty()) {
                    WebView top = POPUPS.get(POPUPS.size() - 1);
                    if (top != null && top.canGoBack()) {
                        top.goBack();
                    } else if (top != null) {
                        closePopup(top);
                    }
                } else if (wv.canGoBack()) {
                    wv.goBack();
                }
                break;
            case NAV_FORWARD:
                if (wv.canGoForward()) {
                    wv.goForward();
                }
                break;
            case NAV_RELOAD:
                if (!POPUPS.isEmpty()) {
                    WebView top = POPUPS.get(POPUPS.size() - 1);
                    if (top != null && top.getVisibility() == View.VISIBLE) {
                        top.reload();
                    } else {
                        wv.reload();
                    }
                } else {
                    wv.reload();
                }
                break;
            case NAV_LOAD_URL:
                if (url != null && !url.isEmpty()) {
                    wv.loadUrl(url);
                }
                break;
            default:
                break;
        }
    }

    public static void closeAll(Activity activity) {
        closeAllPopups();
        hideAll(activity);
        for (WebView wv : WEB_VIEWS.values()) {
            try {
                ViewGroup parent = (ViewGroup) wv.getParent();
                if (parent != null) {
                    parent.removeView(wv);
                }
                wv.stopLoading();
                wv.destroy();
            } catch (Throwable ignored) {
            }
        }
        WEB_VIEWS.clear();
        INITIAL_URLS.clear();
        ERROR_RETRIES.clear();
        PAGE_HAD_ERROR.clear();
        popupOwnerAccountId = -1L;
        container = null;
    }
}
