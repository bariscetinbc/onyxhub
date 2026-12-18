use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::model::default_teams_url;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TeamsStatus {
    NotSignedIn,
    SignedInSaved,
    Running,
    Error(String),
}

impl TeamsStatus {
    pub fn label(&self) -> &'static str {
        match self {
            Self::NotSignedIn => "Ready",
            Self::SignedInSaved => "Session saved",
            Self::Running => "In-App",
            Self::Error(_) => "Error",
        }
    }

    pub fn is_running(&self) -> bool {
        matches!(self, Self::Running)
    }

    pub fn is_signed_in(&self) -> bool {
        matches!(self, Self::Running | Self::SignedInSaved)
    }
}

pub fn teams_profile_dir(account_id: u64) -> PathBuf {
    crate::model::app_data_dir()
        .join("webview_profiles")
        .join(format!("account_{account_id}"))
}

pub fn has_saved_teams_session(account_id: u64) -> bool {
    let dir = teams_profile_dir(account_id);
    if !dir.is_dir() {
        return false;
    }
    std::fs::read_dir(&dir)
        .ok()
        .is_some_and(|mut it| it.next().is_some())
}

pub fn normalize_teams_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return default_teams_url();
    }
    let normalized = if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
        trimmed.to_owned()
    } else {
        format!("https://{trimmed}")
    };
    let lower = normalized.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "https://teams.microsoft.com"
            | "https://teams.microsoft.com/"
            | "https://teams.microsoft.com/v2"
            | "https://teams.microsoft.com/v2/"
    ) || lower.starts_with("https://teams.microsoft.com/dl/launcher/")
        || lower.starts_with("http://teams.microsoft.com/dl/launcher/")
        || lower.starts_with("https://teams.microsoft.com/downloads")
        || lower.starts_with("https://teams.microsoft.com/_")
        || lower.starts_with("https://teams.cloud.microsoft/dl/launcher/")
    {
        return default_teams_url();
    }
    normalized
}

#[cfg(target_os = "linux")]
fn linux_modern_user_agent() -> &'static str {
    static UA: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    UA.get_or_init(|| {
        // Match the PC's installed Chrome major version when available (fallback 158)
        // so strict sites like Slack and Teams never show an outdated-browser block.
        let mut major = 158u32;
        for bin in [
            "google-chrome-stable",
            "google-chrome",
            "chromium",
            "microsoft-edge-stable",
            "brave-browser",
        ] {
            if let Ok(out) = std::process::Command::new(bin).arg("--version").output() {
                if out.status.success() {
                    let s = String::from_utf8_lossy(&out.stdout);
                    for tok in s.split_whitespace() {
                        if let Some(first) = tok.split('.').next() {
                            if let Ok(v) = first.parse::<u32>() {
                                if v >= 140 {
                                    major = v;
                                    break;
                                }
                            }
                        }
                    }
                    break;
                }
            }
        }
        format!(
            "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/{major}.0.0.0 Safari/537.36"
        )
    })
}

#[cfg(not(target_os = "android"))]
const DARK_INIT_JS: &str = r#"
(function() {
  try {
    document.documentElement.style.colorScheme = 'dark';
    var style = document.createElement('style');
    style.textContent = '::-webkit-scrollbar { width: 8px; height: 8px; } ::-webkit-scrollbar-track { background: #060b0e; } ::-webkit-scrollbar-thumb { background: #1e2d37; border-radius: 4px; }';
    (document.head || document.documentElement).appendChild(style);
  } catch (_) {}

  // Some Linux distros (e.g. Arch) compile webkit2gtk-4.1 with ENABLE_WEB_RTC=OFF,
  // leaving window.RTCPeerConnection undefined. When native WebRTC is absent, provide
  // a safe fallback so Microsoft Teams v2's calling SDK does not crash on boot and
  // auto-dismiss the blocking "can't receive or make calls right now" dialog while chatting.
  try {
    if (typeof window.RTCPeerConnection === 'undefined') {
      var StubSDP = function(init) {
        this.type = (init && init.type) || 'offer';
        this.sdp = (init && init.sdp) || '';
      };
      StubSDP.prototype.toJSON = function() { return { type: this.type, sdp: this.sdp }; };
      var StubICE = function(init) {
        this.candidate = (init && init.candidate) || '';
        this.sdpMid = (init && init.sdpMid) || null;
        this.sdpMLineIndex = (init && init.sdpMLineIndex) || null;
      };
      StubICE.prototype.toJSON = function() {
        return { candidate: this.candidate, sdpMid: this.sdpMid, sdpMLineIndex: this.sdpMLineIndex };
      };
      var StubPC = function() {
        this.signalingState = 'stable';
        this.iceGatheringState = 'complete';
        this.iceConnectionState = 'new';
        this.connectionState = 'new';
        this.localDescription = null;
        this.remoteDescription = null;
        this._listeners = {};
      };
      StubPC.prototype.addEventListener = function(t, fn) {
        (this._listeners[t] = this._listeners[t] || []).push(fn);
      };
      StubPC.prototype.removeEventListener = function(t, fn) {
        var list = this._listeners[t];
        if (list) this._listeners[t] = list.filter(function(x) { return x !== fn; });
      };
      StubPC.prototype.dispatchEvent = function() { return true; };
      StubPC.prototype.createOffer = function() { return Promise.resolve(new StubSDP({ type: 'offer', sdp: 'v=0\r\n' })); };
      StubPC.prototype.createAnswer = function() { return Promise.resolve(new StubSDP({ type: 'answer', sdp: 'v=0\r\n' })); };
      StubPC.prototype.setLocalDescription = function(d) { this.localDescription = d || null; return Promise.resolve(); };
      StubPC.prototype.setRemoteDescription = function(d) { this.remoteDescription = d || null; return Promise.resolve(); };
      StubPC.prototype.addIceCandidate = function() { return Promise.resolve(); };
      StubPC.prototype.getSenders = function() { return []; };
      StubPC.prototype.getReceivers = function() { return []; };
      StubPC.prototype.getTransceivers = function() { return []; };
      StubPC.prototype.addTrack = function(track) { return { track: track, getParameters: function() { return { codecs: [], encodings: [] }; }, setParameters: function() { return Promise.resolve(); } }; };
      StubPC.prototype.removeTrack = function() {};
      StubPC.prototype.addTransceiver = function(kind) {
        return { mid: null, direction: 'inactive', currentDirection: 'inactive', sender: { track: null }, receiver: { track: null }, setCodecPreferences: function() {}, stop: function() {} };
      };
      StubPC.prototype.createDataChannel = function(label) {
        return { label: label || '', readyState: 'closed', send: function() {}, close: function() {}, addEventListener: function() {}, removeEventListener: function() {} };
      };
      StubPC.prototype.getStats = function() { return Promise.resolve(new Map()); };
      StubPC.prototype.close = function() { this.signalingState = 'closed'; this.connectionState = 'closed'; this.iceConnectionState = 'closed'; };
      window.RTCSessionDescription = window.RTCSessionDescription || StubSDP;
      window.RTCIceCandidate = window.RTCIceCandidate || StubICE;
      window.RTCPeerConnection = StubPC;
      window.webkitRTCPeerConnection = window.webkitRTCPeerConnection || StubPC;
      if (typeof window.RTCRtpSender === 'undefined') {
        window.RTCRtpSender = { getCapabilities: function() { return { codecs: [], headerExtensions: [] }; } };
      }
      if (typeof window.RTCRtpReceiver === 'undefined') {
        window.RTCRtpReceiver = { getCapabilities: function() { return { codecs: [], headerExtensions: [] }; } };
      }

      var host = (location && location.hostname || '').toLowerCase();
      if (host.indexOf('teams.cloud.microsoft') !== -1 || host.indexOf('teams.microsoft.com') !== -1 || host.indexOf('teams.live.com') !== -1) {
        var dismissTeamsCallError = function() {
          try {
            var dialogs = document.querySelectorAll('[role="dialog"], [role="alertdialog"]');
            for (var i = 0; i < dialogs.length; i++) {
              var d = dialogs[i];
              var txt = (d.innerText || d.textContent || '').toLowerCase();
              if (txt.indexOf("can't receive or make calls right now") !== -1 ||
                  txt.indexOf("cannot receive or make calls right now") !== -1) {
                var btns = d.querySelectorAll('button');
                var clicked = false;
                for (var j = 0; j < btns.length; j++) {
                  var b = btns[j];
                  var label = ((b.innerText || b.getAttribute('aria-label') || '')).trim().toLowerCase();
                  if (label === 'cancel' || label === 'close' || label === 'dismiss' || label === 'ok') {
                    b.click();
                    clicked = true;
                    break;
                  }
                }
                if (!clicked) {
                  d.style.display = 'none';
                }
              }
            }
          } catch (_) {}
        };
        var startObserver = function() {
          dismissTeamsCallError();
          if (document.body) {
            var obs = new MutationObserver(dismissTeamsCallError);
            obs.observe(document.body, { childList: true, subtree: true });
          }
        };
        if (document.readyState === 'loading') {
          document.addEventListener('DOMContentLoaded', startObserver);
        } else {
          startObserver();
        }
      }
    }
  } catch (_) {}
})();
"#;

#[cfg(not(any(target_os = "android", target_os = "macos")))]
fn parse_proxy_config(raw_setting: &str) -> Option<wry::ProxyConfig> {
    let raw = raw_setting.trim();
    let candidate = if !raw.is_empty() {
        raw.to_owned()
    } else {
        std::env::var("ALL_PROXY")
            .or_else(|_| std::env::var("HTTPS_PROXY"))
            .or_else(|_| std::env::var("https_proxy"))
            .ok()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())?
    };
    let lower = candidate.to_ascii_lowercase();
    let (is_socks5, rest) = if let Some(r) = lower.strip_prefix("socks5://") {
        (true, &candidate[candidate.len() - r.len()..])
    } else if let Some(r) = lower.strip_prefix("socks5h://") {
        (true, &candidate[candidate.len() - r.len()..])
    } else if let Some(r) = lower.strip_prefix("http://") {
        (false, &candidate[candidate.len() - r.len()..])
    } else if let Some(r) = lower.strip_prefix("https://") {
        (false, &candidate[candidate.len() - r.len()..])
    } else {
        (false, candidate.as_str())
    };
    let host_port = rest.split('/').next()?.trim();
    let host_port = host_port.rsplit('@').next().unwrap_or(host_port);
    let (host, port) = host_port.rsplit_once(':')?;
    if host.is_empty() || port.is_empty() || !port.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let endpoint = wry::ProxyEndpoint {
        host: host.trim_matches(['[', ']']).to_owned(),
        port: port.to_owned(),
    };
    Some(if is_socks5 {
        wry::ProxyConfig::Socks5(endpoint)
    } else {
        wry::ProxyConfig::Http(endpoint)
    })
}

#[cfg(target_os = "linux")]
fn find_chromium_helper() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        let beside = exe.with_file_name("obsidian-chromium-view");
        if beside.is_file() {
            return Some(beside);
        }
    }
    [
        PathBuf::from("/usr/libexec/obsidian-chat/obsidian-chromium-view"),
        PathBuf::from("/usr/lib/obsidian-chat/obsidian-chromium-view"),
    ]
    .into_iter()
    .find(|cand| cand.is_file())
}

#[cfg(target_os = "linux")]
fn linux_parent_xid(frame: &eframe::Frame) -> Option<u64> {
    use wry::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let handle = frame.window_handle().ok()?;
    match handle.as_raw() {
        RawWindowHandle::Xlib(h) if h.window != 0 => Some(h.window),
        RawWindowHandle::Xcb(h) => Some(h.window.get() as u64),
        _ => None,
    }
}

#[cfg(not(target_os = "android"))]
enum EmbeddedBackend {
    Wry {
        webview: Box<wry::WebView>,
        _context: Box<wry::WebContext>,
    },
    #[cfg(target_os = "linux")]
    Chromium {
        child: Option<std::process::Child>,
        cmd_tx: Option<std::sync::mpsc::Sender<String>>,
        url_rx: std::sync::mpsc::Receiver<String>,
        ready: std::sync::Arc<std::sync::atomic::AtomicBool>,
    },
}

/// Parses standard unread badge counts from web-app document titles such as
/// `"(3) Microsoft Teams"`, `"[12] Slack"`, `"• (2) Discord"`, `"(99+) Messenger"`, or `"* Slack"`.
pub fn parse_unread_from_title(title: &str) -> usize {
    let trimmed = title.trim();
    if trimmed.is_empty() {
        return 0;
    }
    // Check `(N)` / `(N+)` or `[N]` / `[N+]` patterns anywhere near the start
    for (open, close) in [('(', ')'), ('[', ']')] {
        if let Some(start) = trimmed.find(open) {
            let after = &trimmed[start + 1..];
            if let Some(end) = after.find(close) {
                let inner = after[..end].trim().trim_end_matches('+');
                if !inner.is_empty() && inner.chars().all(|c| c.is_ascii_digit()) {
                    if let Ok(n) = inner.parse::<usize>() {
                        return n;
                    }
                }
            }
        }
    }
    // Slack / Discord / Telegram dot/asterisk unread markers like `"* Slack"` or `"• Discord"`
    if trimmed.starts_with("* ") || trimmed.starts_with("• ") || trimmed.starts_with("● ") {
        return 1;
    }
    0
}

#[cfg(not(target_os = "android"))]
struct EmbeddedSlot {
    backend: EmbeddedBackend,
    last_bounds: Option<(i32, i32, u32, u32)>,
    visible: bool,
    current_url: String,
    unread_count: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

#[cfg(not(target_os = "android"))]
impl EmbeddedSlot {
    #[cfg(target_os = "linux")]
    fn is_wry(&self) -> bool {
        matches!(self.backend, EmbeddedBackend::Wry { .. })
    }

    fn set_bounds(&mut self, x: i32, y: i32, w: u32, h: u32) {
        match &mut self.backend {
            EmbeddedBackend::Wry { webview, .. } => {
                let wry_rect = wry::Rect {
                    position: wry::dpi::PhysicalPosition::new(x, y).into(),
                    size: wry::dpi::PhysicalSize::new(w, h).into(),
                };
                let _ = webview.set_bounds(wry_rect);
            }
            #[cfg(target_os = "linux")]
            EmbeddedBackend::Chromium { cmd_tx, .. } => {
                if let Some(tx) = cmd_tx {
                    let _ = tx.send(format!("BOUNDS {x} {y} {w} {h}"));
                }
            }
        }
    }

    fn set_visible(&mut self, vis: bool) {
        match &mut self.backend {
            EmbeddedBackend::Wry { webview, .. } => {
                let _ = webview.set_visible(vis);
            }
            #[cfg(target_os = "linux")]
            EmbeddedBackend::Chromium { cmd_tx, .. } => {
                if let Some(tx) = cmd_tx {
                    let _ = tx.send(if vis { "SHOW" } else { "HIDE" }.to_owned());
                }
            }
        }
        self.visible = vis;
    }

    fn load_url(&mut self, url: &str) -> bool {
        match &mut self.backend {
            EmbeddedBackend::Wry { webview, .. } => {
                if webview.load_url(url).is_ok() {
                    self.current_url = url.to_owned();
                    return true;
                }
                false
            }
            #[cfg(target_os = "linux")]
            EmbeddedBackend::Chromium { cmd_tx, .. } => {
                if let Some(tx) = cmd_tx {
                    if tx.send(format!("NAV {url}")).is_ok() {
                        self.current_url = url.to_owned();
                        return true;
                    }
                }
                false
            }
        }
    }

    fn go_back(&mut self) {
        match &mut self.backend {
            EmbeddedBackend::Wry { webview, .. } => {
                let _ = webview.evaluate_script("window.history.back();");
            }
            #[cfg(target_os = "linux")]
            EmbeddedBackend::Chromium { cmd_tx, .. } => {
                if let Some(tx) = cmd_tx {
                    let _ = tx.send("BACK".to_owned());
                }
            }
        }
    }

    fn go_forward(&mut self) {
        match &mut self.backend {
            EmbeddedBackend::Wry { webview, .. } => {
                let _ = webview.evaluate_script("window.history.forward();");
            }
            #[cfg(target_os = "linux")]
            EmbeddedBackend::Chromium { cmd_tx, .. } => {
                if let Some(tx) = cmd_tx {
                    let _ = tx.send("FORWARD".to_owned());
                }
            }
        }
    }

    fn reload(&mut self) {
        match &mut self.backend {
            EmbeddedBackend::Wry { webview, .. } => {
                let _ = webview.reload();
            }
            #[cfg(target_os = "linux")]
            EmbeddedBackend::Chromium { cmd_tx, .. } => {
                if let Some(tx) = cmd_tx {
                    let _ = tx.send("RELOAD".to_owned());
                }
            }
        }
    }

    fn live_url(&self) -> Option<String> {
        match &self.backend {
            EmbeddedBackend::Wry { webview, .. } => webview
                .url()
                .ok()
                .filter(|u| !u.is_empty())
                .or_else(|| Some(self.current_url.clone())),
            #[cfg(target_os = "linux")]
            EmbeddedBackend::Chromium { .. } => Some(self.current_url.clone()),
        }
    }

    /// Returns `(alive, chromium_failed_on_startup)`.
    fn poll_backend(&mut self) -> (bool, bool) {
        #[cfg(target_os = "linux")]
        if let EmbeddedBackend::Chromium {
            child,
            url_rx,
            ready,
            ..
        } = &mut self.backend
        {
            while let Ok(u) = url_rx.try_recv() {
                if !u.is_empty() {
                    self.current_url = u;
                }
            }
            if let Some(ch) = child.as_mut() {
                if let Ok(Some(_)) = ch.try_wait() {
                    let startup_fail = !ready.load(std::sync::atomic::Ordering::Relaxed);
                    return (false, startup_fail);
                }
            }
        }
        (true, false)
    }
}

#[cfg(not(target_os = "android"))]
impl Drop for EmbeddedSlot {
    fn drop(&mut self) {
        #[cfg(target_os = "linux")]
        if let EmbeddedBackend::Chromium { child, cmd_tx, .. } = &mut self.backend {
            if let Some(tx) = cmd_tx.take() {
                let _ = tx.send("QUIT".to_owned());
            }
            if let Some(mut ch) = child.take() {
                // Reap off the UI thread so closing/reloading never freezes the window,
                // giving Chromium up to 400ms to flush cookies cleanly before SIGKILL.
                let _ = std::thread::Builder::new()
                    .name("obsidian-chromium-reap".to_owned())
                    .spawn(move || {
                        for _ in 0..16 {
                            if matches!(ch.try_wait(), Ok(Some(_))) {
                                return;
                            }
                            std::thread::sleep(Duration::from_millis(25));
                        }
                        let _ = ch.kill();
                        let _ = ch.wait();
                    });
            }
        }
    }
}

#[cfg(target_os = "linux")]
fn try_spawn_linux_chromium(
    frame: &eframe::Frame,
    profile_dir: &std::path::Path,
    url: &str,
    bounds: (i32, i32, u32, u32),
    proxy_url: &str,
) -> Option<EmbeddedSlot> {
    use std::io::{BufRead, BufReader, Write};
    use std::process::{Command, Stdio};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    let helper = find_chromium_helper()?;
    let parent_xid = linux_parent_xid(frame)?;
    let chromium_profile = profile_dir.join("chromium");
    let _ = std::fs::create_dir_all(&chromium_profile);

    let (x, y, w, h) = bounds;
    let mut cmd = Command::new(helper);
    cmd.args([
        "--parent",
        &parent_xid.to_string(),
        "--profile",
        &chromium_profile.to_string_lossy(),
        "--url",
        url,
        "--bounds",
        &x.to_string(),
        &y.to_string(),
        &w.to_string(),
        &h.to_string(),
    ]);
    let trimmed_proxy = proxy_url.trim();
    if !trimmed_proxy.is_empty() {
        cmd.args(["--proxy", trimmed_proxy]);
    }
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());

    let mut child = cmd.spawn().ok()?;
    let mut stdin = child.stdin.take()?;
    let stdout = child.stdout.take()?;

    // Dedicated non-blocking IPC command writer thread so the UI thread NEVER stalls!
    let (cmd_tx, cmd_rx) = std::sync::mpsc::channel::<String>();
    let _ = std::thread::Builder::new()
        .name("obsidian-chromium-tx".to_owned())
        .spawn(move || {
            while let Ok(line) = cmd_rx.recv() {
                let is_quit = line == "QUIT";
                if writeln!(stdin, "{line}").is_err() || stdin.flush().is_err() || is_quit {
                    break;
                }
            }
        });

    let ready = Arc::new(AtomicBool::new(false));
    let ready_rx = Arc::clone(&ready);
    let unread_count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let unread_rx = Arc::clone(&unread_count);
    let (url_tx, url_rx) = std::sync::mpsc::channel::<String>();
    let _ = std::thread::Builder::new()
        .name("obsidian-chromium-rx".to_owned())
        .spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines().map_while(Result::ok) {
                if line == "READY" {
                    ready_rx.store(true, Ordering::Relaxed);
                } else if let Some(u) = line.strip_prefix("URL ") {
                    let _ = url_tx.send(u.trim().to_owned());
                } else if let Some(t) = line.strip_prefix("TITLE ") {
                    unread_rx.store(parse_unread_from_title(t), Ordering::Relaxed);
                }
            }
        });

    Some(EmbeddedSlot {
        backend: EmbeddedBackend::Chromium {
            child: Some(child),
            cmd_tx: Some(cmd_tx),
            url_rx,
            ready,
        },
        last_bounds: Some(bounds),
        visible: true,
        current_url: url.to_owned(),
        unread_count,
    })
}

pub struct TeamsManager {
    #[cfg(not(target_os = "android"))]
    embedded: HashMap<u64, EmbeddedSlot>,
    #[cfg(not(target_os = "android"))]
    pending_nav_tx: std::sync::mpsc::Sender<(u64, String)>,
    #[cfg(not(target_os = "android"))]
    pending_nav_rx: std::sync::mpsc::Receiver<(u64, String)>,
    #[cfg(target_os = "linux")]
    chromium_disabled: bool,
    last_error: HashMap<u64, String>,
    saved_cache: RefCell<HashMap<u64, (bool, Instant)>>,
    active_visible_id: Option<u64>,
}

impl Default for TeamsManager {
    fn default() -> Self {
        Self::new()
    }
}

impl TeamsManager {
    pub fn new() -> Self {
        #[cfg(not(target_os = "android"))]
        let (pending_nav_tx, pending_nav_rx) = std::sync::mpsc::channel();
        Self {
            #[cfg(not(target_os = "android"))]
            embedded: HashMap::new(),
            #[cfg(not(target_os = "android"))]
            pending_nav_tx,
            #[cfg(not(target_os = "android"))]
            pending_nav_rx,
            #[cfg(target_os = "linux")]
            chromium_disabled: false,
            last_error: HashMap::new(),
            saved_cache: RefCell::new(HashMap::new()),
            active_visible_id: None,
        }
    }

    pub fn poll(&mut self) {
        #[cfg(not(target_os = "android"))]
        {
            let mut startup_failed = false;
            self.embedded.retain(|_, slot| {
                let (alive, failed_early) = slot.poll_backend();
                if failed_early {
                    startup_failed = true;
                }
                alive
            });
            #[cfg(target_os = "linux")]
            if startup_failed {
                // Helper binary couldn't start (e.g. missing Qt6 runtime); fall back to WebKitGTK.
                self.chromium_disabled = true;
            }
            #[cfg(not(target_os = "linux"))]
            let _ = startup_failed;
            if let Some(active) = self.active_visible_id {
                if !self.embedded.contains_key(&active) {
                    self.active_visible_id = None;
                }
            }
        }
        #[cfg(target_os = "linux")]
        {
            if gtk::is_initialized() {
                while gtk::events_pending() {
                    gtk::main_iteration_do(false);
                }
            }
        }
    }

    #[cfg(target_os = "linux")]
    pub fn is_wry_visible(&self) -> bool {
        self.active_visible_id
            .and_then(|id| self.embedded.get(&id))
            .is_some_and(|slot| slot.visible && slot.is_wry())
    }

    pub fn status(&self, account_id: u64) -> TeamsStatus {
        #[cfg(not(target_os = "android"))]
        if self.embedded.contains_key(&account_id) {
            return TeamsStatus::Running;
        }
        #[cfg(target_os = "android")]
        if crate::android_bridge::android_webview_is_running(account_id) {
            return TeamsStatus::Running;
        }
        if let Some(err) = self.last_error.get(&account_id) {
            return TeamsStatus::Error(err.clone());
        }
        let now = Instant::now();
        {
            let cache = self.saved_cache.borrow();
            if let Some(&(saved, ts)) = cache.get(&account_id) {
                if now.duration_since(ts) < Duration::from_secs(5) {
                    return if saved {
                        TeamsStatus::SignedInSaved
                    } else {
                        TeamsStatus::NotSignedIn
                    };
                }
            }
        }
        let saved = has_saved_teams_session(account_id);
        self.saved_cache
            .borrow_mut()
            .insert(account_id, (saved, now));
        if saved {
            TeamsStatus::SignedInSaved
        } else {
            TeamsStatus::NotSignedIn
        }
    }

    pub fn current_url(&self, account_id: u64) -> Option<String> {
        #[cfg(not(target_os = "android"))]
        if let Some(slot) = self.embedded.get(&account_id) {
            return slot.live_url();
        }
        let _ = account_id;
        None
    }

    pub fn unread_count(&self, account_id: u64) -> usize {
        #[cfg(not(target_os = "android"))]
        if let Some(slot) = self.embedded.get(&account_id) {
            return slot.unread_count.load(std::sync::atomic::Ordering::Relaxed);
        }
        let _ = account_id;
        0
    }

    pub fn total_unread(&self) -> usize {
        #[cfg(not(target_os = "android"))]
        {
            self.embedded
                .values()
                .map(|s| s.unread_count.load(std::sync::atomic::Ordering::Relaxed))
                .sum()
        }
        #[cfg(target_os = "android")]
        0
    }

#[cfg(any(not(target_os = "android"), test))]
pub fn build_web_init_script(custom_css: &str) -> String {
    #[cfg(not(target_os = "android"))]
    let mut script = DARK_INIT_JS.to_owned();
    #[cfg(target_os = "android")]
    let mut script = String::new();
    let trimmed = custom_css.trim();
    if !trimmed.is_empty() {
        let json_css = serde_json::to_string(trimmed).unwrap_or_else(|_| "\"\"".to_owned());
        script.push_str(&format!(
            "\n(function(){{try{{var id='onyxhub-custom-css';var el=document.getElementById(id)||document.createElement('style');el.id=id;el.textContent={json_css};(document.head||document.documentElement).appendChild(el);}}catch(_){{}}}})();"
        ));
    }
    script
}

/// Synchronizes pure built-in in-window WebViews with the active egui canvas rect.
/// On Linux with Qt6WebEngine installed, embeds full Chromium (native WebRTC for
/// Microsoft Teams voice/video calls!). Falls back cleanly to built-in wry WebKitGTK.
pub fn sync_embedded(
    &mut self,
    frame: &eframe::Frame,
    ctx: &egui::Context,
    target: Option<(u64, String, egui::Rect)>,
    proxy_url: &str,
    custom_web_css: &str,
) {
    #[cfg(target_os = "android")]
    {
        let _ = (frame, proxy_url, custom_web_css);
            let Some((account_id, raw_url, egui_rect)) = target else {
                self.hide_all();
                return;
            };
            if egui_rect.width() < 24.0 || egui_rect.height() < 24.0 {
                self.hide_all();
                return;
            }
            let (x, y, w, h) = crate::android_bridge::egui_rect_to_android_window_px(
                egui_rect,
                ctx.pixels_per_point(),
            );
            crate::android_bridge::android_webview_sync(Some((
                account_id,
                normalize_teams_url(&raw_url),
                x,
                y,
                w,
                h,
            )));
            self.active_visible_id = Some(account_id);
            return;
        }

        #[cfg(not(target_os = "android"))]
        {
            #[cfg(target_os = "macos")]
            let _ = proxy_url;

            while let Ok((acc_id, nav_url)) = self.pending_nav_rx.try_recv() {
                if let Some(slot) = self.embedded.get_mut(&acc_id) {
                    slot.load_url(&nav_url);
                }
            }

            let Some((account_id, raw_url, egui_rect)) = target else {
                self.hide_all();
                self.poll();
                return;
            };

            if egui_rect.width() < 24.0 || egui_rect.height() < 24.0 {
                self.hide_all();
                self.poll();
                return;
            }

            // Hide any other account's embedded WebView (keeps its live session warm in memory!)
            for (&other_id, slot) in &mut self.embedded {
                if other_id != account_id && slot.visible {
                    slot.set_visible(false);
                }
            }

            let ppp = ctx.pixels_per_point();
            let x = (egui_rect.left() * ppp).round() as i32;
            let y = (egui_rect.top() * ppp).round() as i32;
            let w = (egui_rect.width() * ppp).round().max(1.0) as u32;
            let h = (egui_rect.height() * ppp).round().max(1.0) as u32;

            if let Some(slot) = self.embedded.get_mut(&account_id) {
                if slot.last_bounds != Some((x, y, w, h)) {
                    slot.set_bounds(x, y, w, h);
                    slot.last_bounds = Some((x, y, w, h));
                }
                if !slot.visible {
                    slot.set_visible(true);
                }
                self.active_visible_id = Some(account_id);
                self.poll();
                return;
            }

            if self.last_error.contains_key(&account_id) {
                self.active_visible_id = None;
                return;
            }

            let url = normalize_teams_url(&raw_url);
            let profile_dir = teams_profile_dir(account_id);
            if let Err(e) = std::fs::create_dir_all(&profile_dir) {
                self.last_error.insert(
                    account_id,
                    format!("Could not prepare isolated app profile folder: {e}"),
                );
                return;
            }

            // On Linux, prefer the embedded Chromium (Qt6WebEngine) engine when available
            // so Microsoft Teams / Discord voice & video calls work natively via real WebRTC!
            #[cfg(target_os = "linux")]
            if !self.chromium_disabled {
                if let Some(slot) =
                    try_spawn_linux_chromium(frame, &profile_dir, &url, (x, y, w, h), proxy_url)
                {
                    self.last_error.remove(&account_id);
                    self.saved_cache.borrow_mut().remove(&account_id);
                    self.embedded.insert(account_id, slot);
                    self.active_visible_id = Some(account_id);
                    self.poll();
                    return;
                }
            }

            let wry_rect = wry::Rect {
                position: wry::dpi::PhysicalPosition::new(x, y).into(),
                size: wry::dpi::PhysicalSize::new(w, h).into(),
            };

            #[cfg(target_os = "linux")]
            if !gtk::is_initialized() && gtk::init().is_err() {
                self.last_error.insert(
                    account_id,
                    "Could not initialize GTK for embedded web apps.".to_owned(),
                );
                return;
            }

            let mut web_ctx = wry::WebContext::new(Some(profile_dir));
            let nav_tx = self.pending_nav_tx.clone();
            let wry_unread = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let wry_unread_cb = std::sync::Arc::clone(&wry_unread);
            let init_script = Self::build_web_init_script(custom_web_css);
            let mut builder = wry::WebViewBuilder::new_with_web_context(&mut web_ctx)
                .with_bounds(wry_rect)
                .with_visible(true)
                .with_autoplay(true)
                .with_clipboard(true)
                .with_background_color((6, 11, 14, 255))
                .with_initialization_script(init_script)
                .with_document_title_changed_handler(move |title| {
                    wry_unread_cb.store(
                        parse_unread_from_title(&title),
                        std::sync::atomic::Ordering::Relaxed,
                    );
                })
                .with_new_window_req_handler(move |popup_url, _features| {
                    if popup_url.starts_with("http://") || popup_url.starts_with("https://") {
                        let _ = nav_tx.send((account_id, popup_url));
                    }
                    wry::NewWindowResponse::Deny
                });

            #[cfg(not(target_os = "linux"))]
            {
                builder = builder.with_url(&url);
            }

            #[cfg(target_os = "linux")]
            {
                builder = builder.with_user_agent(linux_modern_user_agent());
            }

            #[cfg(not(target_os = "macos"))]
            if let Some(proxy_cfg) = parse_proxy_config(proxy_url) {
                builder = builder.with_proxy_config(proxy_cfg);
            }

            match builder.build_as_child(frame) {
                Ok(webview) => {
                    // Enable WebRTC, MediaStream, MediaCapabilities, WebAudio/WebGL, and
                    // mic/camera/device-info/notification permissions on Linux WebKitGTK BEFORE
                    // navigating so Microsoft Teams calling initializes cleanly.
                    #[cfg(target_os = "linux")]
                    {
                        use webkit2gtk::{PermissionRequestExt, SettingsExt, WebViewExt};
                        use wry::WebViewExtUnix;

                        let wk = webview.webview();
                        if let Some(settings) = wk.settings() {
                            settings.set_enable_webrtc(true);
                            settings.set_enable_media_stream(true);
                            settings.set_enable_media_capabilities(true);
                            settings.set_enable_media(true);
                            settings.set_enable_mediasource(true);
                            settings.set_enable_encrypted_media(true);
                            settings.set_enable_webaudio(true);
                            settings.set_enable_webgl(true);
                            settings.set_media_playback_allows_inline(true);
                            settings.set_media_playback_requires_user_gesture(false);
                        }
                        let trusted_host = url
                            .strip_prefix("https://")
                            .or_else(|| url.strip_prefix("http://"))
                            .and_then(|s| s.split(['/', '?', '#', ':']).next())
                            .unwrap_or("")
                            .to_ascii_lowercase();
                        wk.connect_permission_request(move |view, req| {
                            let cur = view
                                .uri()
                                .map(|u| u.to_string().to_ascii_lowercase())
                                .unwrap_or_default();
                            let cur_host = cur
                                .strip_prefix("https://")
                                .and_then(|s| s.split(['/', '?', '#', ':']).next())
                                .unwrap_or("");
                            let allowed = !cur_host.is_empty()
                                && (cur_host == trusted_host
                                    || cur_host.ends_with(".teams.microsoft.com")
                                    || cur_host.ends_with(".teams.cloud.microsoft")
                                    || cur_host == "teams.cloud.microsoft"
                                    || cur_host == "teams.live.com"
                                    || cur_host.ends_with(".discord.com")
                                    || cur_host == "discord.com"
                                    || cur_host.ends_with(".slack.com")
                                    || cur_host.ends_with(".telegram.org")
                                    || cur_host.ends_with(".messenger.com")
                                    || cur_host.ends_with(".instagram.com")
                                    || cur_host == "chat.google.com"
                                    || cur_host.ends_with(".element.io"));
                            if allowed {
                                req.allow();
                            } else {
                                req.deny();
                            }
                            true
                        });
                        let _ = webview.load_url(&url);
                    }

                    self.last_error.remove(&account_id);
                    self.saved_cache.borrow_mut().remove(&account_id);
                    self.embedded.insert(
                        account_id,
                        EmbeddedSlot {
                            backend: EmbeddedBackend::Wry {
                                webview: Box::new(webview),
                                _context: Box::new(web_ctx),
                            },
                            last_bounds: Some((x, y, w, h)),
                            visible: true,
                            current_url: url,
                            unread_count: wry_unread,
                        },
                    );
                    self.active_visible_id = Some(account_id);
                    self.poll();
                }
                Err(err) => {
                    self.last_error.insert(
                        account_id,
                        format!("Could not embed web view inside OnyxHub: {err}"),
                    );
                    self.active_visible_id = None;
                }
            }
        }
    }

    pub fn navigate(&mut self, account_id: u64, raw_url: &str) {
        let url = normalize_teams_url(raw_url);
        self.last_error.remove(&account_id);
        #[cfg(not(target_os = "android"))]
        if let Some(slot) = self.embedded.get_mut(&account_id) {
            slot.load_url(&url);
        }
        #[cfg(target_os = "android")]
        {
            crate::android_bridge::android_webview_nav(
                account_id,
                crate::android_bridge::AndroidWebNav::LoadUrl(url),
            );
        }
    }

    pub fn go_back(&mut self, account_id: u64) {
        #[cfg(not(target_os = "android"))]
        if let Some(slot) = self.embedded.get_mut(&account_id) {
            slot.go_back();
        }
        #[cfg(target_os = "android")]
        crate::android_bridge::android_webview_nav(
            account_id,
            crate::android_bridge::AndroidWebNav::Back,
        );
    }

    pub fn go_forward(&mut self, account_id: u64) {
        #[cfg(not(target_os = "android"))]
        if let Some(slot) = self.embedded.get_mut(&account_id) {
            slot.go_forward();
        }
        #[cfg(target_os = "android")]
        crate::android_bridge::android_webview_nav(
            account_id,
            crate::android_bridge::AndroidWebNav::Forward,
        );
    }

    pub fn reload_embedded(&mut self, account_id: u64) {
        self.last_error.remove(&account_id);
        #[cfg(not(target_os = "android"))]
        if let Some(slot) = self.embedded.get_mut(&account_id) {
            slot.reload();
        }
        #[cfg(target_os = "android")]
        crate::android_bridge::android_webview_nav(
            account_id,
            crate::android_bridge::AndroidWebNav::Reload,
        );
    }

    pub fn hide_all(&mut self) {
        #[cfg(not(target_os = "android"))]
        for slot in self.embedded.values_mut() {
            if slot.visible {
                slot.set_visible(false);
            }
        }
        #[cfg(target_os = "android")]
        crate::android_bridge::android_webview_sync(None);
        self.active_visible_id = None;
    }

    pub fn close_all(&mut self) {
        self.hide_all();
        #[cfg(not(target_os = "android"))]
        self.embedded.clear();
        #[cfg(target_os = "android")]
        crate::android_bridge::android_webview_close_all();
    }

    pub fn stop(&mut self, account_id: u64) {
        self.saved_cache.borrow_mut().remove(&account_id);
        self.last_error.remove(&account_id);
        #[cfg(not(target_os = "android"))]
        if let Some(mut slot) = self.embedded.remove(&account_id) {
            slot.set_visible(false);
        }
        #[cfg(target_os = "android")]
        crate::android_bridge::android_webview_nav(
            account_id,
            crate::android_bridge::AndroidWebNav::Close,
        );
        if self.active_visible_id == Some(account_id) {
            self.active_visible_id = None;
        }
    }

    pub fn logout_and_wipe(&mut self, account_id: u64) {
        self.stop(account_id);
        #[cfg(target_os = "android")]
        crate::android_bridge::android_webview_clear_data();
        #[cfg(not(target_os = "android"))]
        std::thread::sleep(Duration::from_millis(450));
        for folder in ["webview_profiles", "chrome_profiles", "teams_profiles"] {
            let dir = crate::model::app_data_dir()
                .join(folder)
                .join(format!("account_{account_id}"));
            if dir.exists() {
                let _ = std::fs::remove_dir_all(&dir);
            }
        }
        self.saved_cache
            .borrow_mut()
            .insert(account_id, (false, Instant::now()));
    }

    /// Opens an explicit external web link (such as the GitHub release page) in the OS browser.
    pub fn open_in_system_browser(&self, raw_url: &str) -> Result<(), String> {
        let trimmed = raw_url.trim();
        let url = if trimmed.starts_with("mailto:") {
            trimmed.to_owned()
        } else {
            normalize_teams_url(trimmed)
        };
        let safe_scheme =
            url.starts_with("https://") || url.starts_with("http://") || url.starts_with("mailto:");
        let has_unsafe_chars = url.chars().any(|c| {
            c.is_control()
                || matches!(
                    c,
                    '\r' | '\n' | '\0' | '\t' | '"' | '\'' | '`' | '$' | '|' | '<' | '>' | ';'
                )
        });
        if !safe_scheme || has_unsafe_chars {
            return Err("Blocked unsafe URL".to_owned());
        }
        #[cfg(target_os = "android")]
        {
            return if crate::android_bridge::open_url(&url) {
                Ok(())
            } else {
                Err(format!("Could not open {url} on Android"))
            };
        }
        #[cfg(not(target_os = "android"))]
        {
            use std::process::{Command, Stdio};
            let res = {
                #[cfg(target_os = "windows")]
                {
                    Command::new("rundll32.exe")
                        .args(["url.dll,FileProtocolHandler", &url])
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn()
                }
                #[cfg(target_os = "macos")]
                {
                    Command::new("open")
                        .arg(&url)
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn()
                }
                #[cfg(not(any(target_os = "windows", target_os = "macos")))]
                {
                    Command::new("xdg-open")
                        .arg(&url)
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn()
                }
            };
            res.map(|_| ())
                .map_err(|e| format!("Could not open {url}: {e}"))
        }
    }
}

impl Drop for TeamsManager {
    fn drop(&mut self) {
        self.close_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_webapp_unread_titles() {
        assert_eq!(parse_unread_from_title("(3) Microsoft Teams"), 3);
        assert_eq!(parse_unread_from_title("[12] Slack"), 12);
        assert_eq!(parse_unread_from_title("(99+) Messenger"), 99);
        assert_eq!(parse_unread_from_title("• (2) Discord"), 2);
        assert_eq!(parse_unread_from_title("* Slack"), 1);
        assert_eq!(parse_unread_from_title("Microsoft Teams"), 0);
    }

    #[test]
    fn builds_custom_css_init_script_safely() {
        let empty = TeamsManager::build_web_init_script("   \n ");
        assert!(!empty.contains("onyxhub-custom-css"));
        let with_css =
            TeamsManager::build_web_init_script("body { color: 'white';\nfont-size: 15px; }");
        assert!(with_css.contains("onyxhub-custom-css"));
        assert!(with_css.contains("font-size: 15px;"));
    }

    #[test]
    fn normalizes_legacy_teams_urls_to_cloud_microsoft() {
        assert_eq!(normalize_teams_url(""), "https://teams.cloud.microsoft/");
        assert_eq!(
            normalize_teams_url("teams.microsoft.com"),
            "https://teams.cloud.microsoft/"
        );
        assert_eq!(
            normalize_teams_url("https://teams.microsoft.com/"),
            "https://teams.cloud.microsoft/"
        );
        assert_eq!(
            normalize_teams_url("https://teams.microsoft.com/v2/"),
            "https://teams.cloud.microsoft/"
        );
        assert_eq!(
            normalize_teams_url("https://teams.microsoft.com/dl/launcher/launcher.html?url=test"),
            "https://teams.cloud.microsoft/"
        );
        assert_eq!(
            normalize_teams_url("https://teams.microsoft.com/_#/conversations/123"),
            "https://teams.cloud.microsoft/"
        );
        assert_eq!(
            normalize_teams_url("https://teams.cloud.microsoft/"),
            "https://teams.cloud.microsoft/"
        );
        assert_eq!(
            normalize_teams_url("https://teams.live.com/v2/"),
            "https://teams.live.com/v2/"
        );
        assert_eq!(
            normalize_teams_url("https://app.slack.com/client"),
            "https://app.slack.com/client"
        );
    }
}
