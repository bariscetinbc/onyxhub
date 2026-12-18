#include <QApplication>
#include <QClipboard>
#include <QColor>
#include <QContextMenuEvent>
#include <QCoreApplication>
#include <QDesktopServices>
#include <QDir>
#include <QMenu>
#include <QNetworkProxy>
#include <QPalette>
#include <QSocketNotifier>
#include <QString>
#include <QTimer>
#include <QUrl>
#include <QWebEngineContextMenuRequest>
#include <QWebEnginePage>
#include <QWebEngineProfile>
#include <QWebEngineScript>
#include <QWebEngineScriptCollection>
#include <QWebEngineSettings>
#include <QWebEngineView>
#include <QWindow>
#if QT_VERSION >= QT_VERSION_CHECK(6, 8, 0)
#include <QWebEnginePermission>
#endif

#include <cerrno>
#include <csignal>
#include <cstdlib>
#include <fcntl.h>
#include <iostream>
#include <string>
#include <sys/prctl.h>
#include <unistd.h>

// Custom QWebEngineView with a clean obsidian-dark right-click context menu
// (Copy, Paste, Copy Link, Open Link in Browser, Back, Forward, Reload).
class EmbeddedChromiumView : public QWebEngineView {
public:
    explicit EmbeddedChromiumView(QWidget* parent = nullptr) : QWebEngineView(parent) {}

protected:
    void contextMenuEvent(QContextMenuEvent* event) override {
        auto* req = lastContextMenuRequest();
        QMenu menu(this);
        menu.setStyleSheet(
            "QMenu { background-color: #0d141a; color: #e8edf0; border: 1px solid #23313b; border-radius: 8px; padding: 4px; }"
            "QMenu::item { padding: 6px 18px; border-radius: 5px; }"
            "QMenu::item:selected { background-color: #1b252d; color: #00a884; }"
            "QMenu::separator { height: 1px; background: #1e2d37; margin: 4px 8px; }"
        );
        if (req) {
            if (!req->selectedText().isEmpty()) {
                menu.addAction("Copy", [this]() { triggerPageAction(QWebEnginePage::Copy); });
            }
            if (req->isContentEditable()) {
                menu.addAction("Paste", [this]() { triggerPageAction(QWebEnginePage::Paste); });
                menu.addAction("Select All", [this]() { triggerPageAction(QWebEnginePage::SelectAll); });
            }
            if (req->linkUrl().isValid()) {
                QUrl link = req->linkUrl();
                if (!menu.isEmpty()) menu.addSeparator();
                menu.addAction("Open Link in Browser", [link]() {
                    QDesktopServices::openUrl(link);
                });
                menu.addAction("Copy Link Address", [link]() {
                    if (auto* cb = QApplication::clipboard()) {
                        cb->setText(link.toString());
                    }
                });
            }
        }
        if (!menu.isEmpty()) menu.addSeparator();
        menu.addAction("Back", this, &QWebEngineView::back);
        menu.addAction("Forward", this, &QWebEngineView::forward);
        menu.addAction("Reload", this, &QWebEngineView::reload);
        menu.exec(event->globalPos());
    }
};

// Custom QWebEnginePage that keeps popups/OAuth inside the same embedded view
// (zero separate popup windows!) and handles navigation cleanly.
class EmbeddedChromiumPage : public QWebEnginePage {
public:
    EmbeddedChromiumPage(QWebEngineProfile* profile, QObject* parent = nullptr)
        : QWebEnginePage(profile, parent) {}

protected:
    QWebEnginePage* createWindow(WebWindowType) override {
        auto* temp = new QWebEnginePage(profile(), this);
        connect(temp, &QWebEnginePage::urlChanged, this, [this, temp](const QUrl& u) {
            if (u.isValid() && (u.scheme() == "https" || u.scheme() == "http")) {
                this->setUrl(u);
                temp->deleteLater();
            }
        });
        QTimer::singleShot(15000, temp, &QObject::deleteLater);
        return temp;
    }
};

static void applyProxyIfSet(const QString& rawProxy) {
    QString raw = rawProxy.trimmed();
    if (raw.isEmpty()) {
        raw = QString::fromLocal8Bit(qgetenv("ALL_PROXY")).trimmed();
    }
    if (raw.isEmpty()) {
        raw = QString::fromLocal8Bit(qgetenv("HTTPS_PROXY")).trimmed();
    }
    if (raw.isEmpty()) {
        raw = QString::fromLocal8Bit(qgetenv("https_proxy")).trimmed();
    }
    if (raw.isEmpty()) {
        return;
    }
    QUrl u(raw.contains("://") ? raw : ("http://" + raw));
    if (!u.isValid() || u.host().isEmpty() || u.port() <= 0) {
        return;
    }
    QNetworkProxy proxy;
    QString scheme = u.scheme().toLower();
    if (scheme == "socks5" || scheme == "socks5h") {
        proxy.setType(QNetworkProxy::Socks5Proxy);
    } else {
        proxy.setType(QNetworkProxy::HttpProxy);
    }
    proxy.setHostName(u.host());
    proxy.setPort(static_cast<quint16>(u.port()));
    if (!u.userName().isEmpty()) {
        proxy.setUser(u.userName());
    }
    if (!u.password().isEmpty()) {
        proxy.setPassword(u.password());
    }
    QNetworkProxy::setApplicationProxy(proxy);
}

static QString cleanChromeUserAgent(const QString& defaultUa) {
    QString ua = defaultUa;
    int idx = ua.indexOf("QtWebEngine/");
    if (idx != -1) {
        int end = ua.indexOf(' ', idx);
        if (end != -1) {
            ua.remove(idx, end - idx + 1);
        } else {
            ua.remove(idx, ua.length() - idx);
        }
    }
    return ua;
}

int main(int argc, char** argv) {
    // Ensure this helper exits immediately if Obsidian Chat exits or is terminated.
    prctl(PR_SET_PDEATHSIG, SIGTERM);
    std::signal(SIGTERM, [](int) { std::_Exit(0); });
    std::signal(SIGINT, [](int) { std::_Exit(0); });

    // Match Obsidian Chat's X11/XWayland backend for child window embedding.
    qputenv("QT_QPA_PLATFORM", "xcb");
    if (qEnvironmentVariableIsEmpty("QTWEBENGINE_CHROMIUM_FLAGS")) {
        qputenv(
            "QTWEBENGINE_CHROMIUM_FLAGS",
            "--enable-features=WebRTCPipeWireCapturer --autoplay-policy=no-user-gesture-required --disable-background-timer-throttling"
        );
    }

    WId parentXid = 0;
    QString profileDir;
    QString initialUrl;
    QString proxyUrl;
    int initX = 0, initY = 0, initW = 800, initH = 600;

    for (int i = 1; i < argc; ++i) {
        std::string arg = argv[i];
        if (arg == "--parent" && i + 1 < argc) {
            parentXid = static_cast<WId>(std::strtoull(argv[++i], nullptr, 10));
        } else if (arg == "--profile" && i + 1 < argc) {
            profileDir = QString::fromUtf8(argv[++i]);
        } else if (arg == "--url" && i + 1 < argc) {
            initialUrl = QString::fromUtf8(argv[++i]);
        } else if (arg == "--proxy" && i + 1 < argc) {
            proxyUrl = QString::fromUtf8(argv[++i]);
        } else if (arg == "--bounds" && i + 4 < argc) {
            initX = std::atoi(argv[++i]);
            initY = std::atoi(argv[++i]);
            initW = std::atoi(argv[++i]);
            initH = std::atoi(argv[++i]);
        }
    }

    if (parentXid == 0 || initialUrl.isEmpty()) {
        return 2;
    }

    QCoreApplication::setAttribute(Qt::AA_ShareOpenGLContexts);
    QApplication app(argc, argv);
    app.setQuitOnLastWindowClosed(false);
    applyProxyIfSet(proxyUrl);

    if (profileDir.isEmpty()) {
        profileDir = QDir::tempPath() + "/obsidian-chromium-default";
    }
    QDir().mkpath(profileDir);

    auto* profile = new QWebEngineProfile(QString("obsidian-%1").arg(qHash(profileDir)));
    profile->setPersistentStoragePath(profileDir);
    profile->setCachePath(profileDir + "/cache");
    profile->setPersistentCookiesPolicy(QWebEngineProfile::ForcePersistentCookies);
    profile->setHttpUserAgent(cleanChromeUserAgent(profile->httpUserAgent()));

    QWebEngineScript darkScript;
    darkScript.setName("obsidian-dark-init");
    darkScript.setInjectionPoint(QWebEngineScript::DocumentCreation);
    darkScript.setRunsOnSubFrames(true);
    darkScript.setWorldId(QWebEngineScript::MainWorld);
    darkScript.setSourceCode(R"(
        (function() {
          try {
            document.documentElement.style.colorScheme = 'dark';
            var style = document.createElement('style');
            style.textContent = '::-webkit-scrollbar { width: 8px; height: 8px; } ::-webkit-scrollbar-track { background: #060b0e; } ::-webkit-scrollbar-thumb { background: #1e2d37; border-radius: 4px; }';
            (document.head || document.documentElement).appendChild(style);
          } catch (_) {}
        })();
    )");
    profile->scripts()->insert(darkScript);

    auto* page = new EmbeddedChromiumPage(profile);
    page->setBackgroundColor(QColor(6, 11, 14));

    auto* settings = page->settings();
    settings->setAttribute(QWebEngineSettings::PlaybackRequiresUserGesture, false);
    settings->setAttribute(QWebEngineSettings::ScreenCaptureEnabled, true);
    settings->setAttribute(QWebEngineSettings::JavascriptCanAccessClipboard, false);
    settings->setAttribute(QWebEngineSettings::JavascriptCanPaste, false);
    settings->setAttribute(QWebEngineSettings::WebGLEnabled, true);
    settings->setAttribute(QWebEngineSettings::Accelerated2dCanvasEnabled, true);
    settings->setAttribute(QWebEngineSettings::LocalStorageEnabled, true);
    settings->setAttribute(QWebEngineSettings::FullScreenSupportEnabled, true);
    settings->setAttribute(QWebEngineSettings::WebRTCPublicInterfacesOnly, true);

    auto isTrustedPermissionOrigin = [](const QUrl& origin) -> bool {
        if (origin.scheme().compare("https", Qt::CaseInsensitive) != 0) {
            return false;
        }
        const QString h = origin.host().toLower();
        return h == "teams.cloud.microsoft"
            || h == "teams.live.com"
            || h == "teams.microsoft.com"
            || h.endsWith(".teams.cloud.microsoft")
            || h.endsWith(".teams.microsoft.com")
            || h == "discord.com"
            || h.endsWith(".discord.com")
            || h.endsWith(".slack.com")
            || h.endsWith(".telegram.org")
            || h.endsWith(".messenger.com")
            || h.endsWith(".instagram.com")
            || h == "chat.google.com"
            || h.endsWith(".element.io");
    };

#if QT_VERSION >= QT_VERSION_CHECK(6, 8, 0)
    QObject::connect(page, &QWebEnginePage::permissionRequested, [isTrustedPermissionOrigin](QWebEnginePermission perm) {
        if (isTrustedPermissionOrigin(perm.origin())) {
            perm.grant();
        } else {
            perm.deny();
        }
    });
#else
    QObject::connect(
        page,
        &QWebEnginePage::featurePermissionRequested,
        page,
        [page, isTrustedPermissionOrigin](const QUrl& origin, QWebEnginePage::Feature feature) {
            page->setFeaturePermission(
                origin,
                feature,
                isTrustedPermissionOrigin(origin)
                    ? QWebEnginePage::PermissionGrantedByUser
                    : QWebEnginePage::PermissionDeniedByUser
            );
        }
    );
#endif

    QWindow* foreignParent = QWindow::fromWinId(parentXid);
    auto* view = new EmbeddedChromiumView();
    view->setPage(page);
    // CRITICAL on KDE Plasma / KWin XWayland: BypassWindowManagerHint + FramelessWindowHint
    // guarantees KWin NEVER decorates or creates a ghost top-level frame window before
    // Qt reparents the view directly inside Obsidian Chat's X11 window!
    view->setWindowFlags(Qt::FramelessWindowHint | Qt::BypassWindowManagerHint);
    view->setFocusPolicy(Qt::StrongFocus);
    view->setAttribute(Qt::WA_NativeWindow, true);
    view->setAttribute(Qt::WA_DontCreateNativeAncestors, true);
    view->setAttribute(Qt::WA_OpaquePaintEvent, true);
    view->setAutoFillBackground(true);
    QPalette pal = view->palette();
    pal.setColor(QPalette::Window, QColor(6, 11, 14));
    view->setPalette(pal);

    // Reparent ONCE at creation so Qt never destroys/recreates Chromium's GL surface later.
    view->winId();
    if (view->windowHandle() && foreignParent) {
        view->windowHandle()->setParent(foreignParent);
    }

    int lastLx = -1, lastLy = -1, lastLw = -1, lastLh = -1;
    auto applyBounds = [&](int px, int py, int pw, int ph) {
        qreal dpr = view->devicePixelRatioF();
        if (dpr <= 0.1) dpr = 1.0;
        int lx = qRound(px / dpr);
        int ly = qRound(py / dpr);
        int lw = qMax(1, qRound(pw / dpr));
        int lh = qMax(1, qRound(ph / dpr));
        if (lx == lastLx && ly == lastLy && lw == lastLw && lh == lastLh) {
            return;
        }
        lastLx = lx;
        lastLy = ly;
        lastLw = lw;
        lastLh = lh;
        view->setGeometry(lx, ly, lw, lh);
    };

    QObject::connect(view, &QWebEngineView::urlChanged, [](const QUrl& u) {
        if (u.isValid() && !u.toString().isEmpty()) {
            std::cout << "URL " << u.toString().toStdString() << std::endl;
        }
    });

    QObject::connect(view, &QWebEngineView::titleChanged, [](const QString& title) {
        std::string clean = title.toStdString();
        for (char& ch : clean) {
            if (ch == '\r' || ch == '\n') ch = ' ';
        }
        std::cout << "TITLE " << clean << std::endl;
    });

    applyBounds(initX, initY, initW, initH);
    view->load(QUrl(initialUrl));
    view->show();
    if (view->windowHandle() && foreignParent && view->windowHandle()->parent() != foreignParent) {
        view->windowHandle()->setParent(foreignParent);
        view->setGeometry(lastLx, lastLy, lastLw, lastLh);
    }

    std::cout << "READY" << std::endl;

    // Make stdin strictly non-blocking so Qt's event loop can NEVER stall on pipe reads.
    int flags = ::fcntl(STDIN_FILENO, F_GETFL, 0);
    if (flags >= 0) {
        ::fcntl(STDIN_FILENO, F_SETFL, flags | O_NONBLOCK);
    }

    std::string pendingBuf;
    auto* stdinNotifier = new QSocketNotifier(STDIN_FILENO, QSocketNotifier::Read, &app);
    QObject::connect(stdinNotifier, &QSocketNotifier::activated, [&]() {
        char chunk[4096];
        bool eof = false;
        for (;;) {
            ssize_t n = ::read(STDIN_FILENO, chunk, sizeof(chunk));
            if (n > 0) {
                pendingBuf.append(chunk, static_cast<size_t>(n));
            } else if (n == 0) {
                eof = true;
                break;
            } else {
                if (errno == EAGAIN || errno == EWOULDBLOCK) {
                    break;
                }
                eof = true;
                break;
            }
        }

        // Coalesce bursty BOUNDS commands so resizing stays silky smooth!
        bool hasBounds = false;
        int bx = 0, by = 0, bw = 1, bh = 1;
        size_t nl;
        while ((nl = pendingBuf.find('\n')) != std::string::npos) {
            std::string line = pendingBuf.substr(0, nl);
            pendingBuf.erase(0, nl + 1);
            if (!line.empty() && line.back() == '\r') {
                line.pop_back();
            }
            if (line.rfind("BOUNDS ", 0) == 0) {
                int x = 0, y = 0, w = 1, h = 1;
                if (std::sscanf(line.c_str() + 7, "%d %d %d %d", &x, &y, &w, &h) == 4) {
                    hasBounds = true;
                    bx = x;
                    by = y;
                    bw = w;
                    bh = h;
                }
            } else if (line == "SHOW") {
                if (!view->isVisible()) {
                    view->show();
                }
            } else if (line == "HIDE") {
                if (view->isVisible()) {
                    view->hide();
                }
            } else if (line == "BACK") {
                view->back();
            } else if (line == "FORWARD") {
                view->forward();
            } else if (line == "RELOAD") {
                view->reload();
            } else if (line.rfind("NAV ", 0) == 0) {
                QString target = QString::fromUtf8(line.c_str() + 4).trimmed();
                if (!target.isEmpty()) {
                    view->load(QUrl(target));
                }
            } else if (line == "QUIT") {
                eof = true;
                break;
            }
        }

        if (hasBounds) {
            applyBounds(bx, by, bw, bh);
        }

        if (eof) {
            stdinNotifier->setEnabled(false);
            QTimer::singleShot(400, []() { std::_Exit(0); });
            view->hide();
            delete view;
            delete page;
            delete profile;
            app.quit();
        }
    });

    int code = app.exec();
    std::_Exit(code);
}
