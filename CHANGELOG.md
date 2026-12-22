# Changelog

All notable changes to **OnyxHub** (formerly Obsidian Chat) are documented in this file.

## v3.3.2

### Instant Android First Start (Fixes "OnyxHub isn't responding" ANR) & Single-Runner macOS Builds
- **Non-Blocking Android Startup**: Offloaded saved-state loading, JSON parsing, journal replay, Android system font loading, and background-service sync off the UI thread on Android so the first frame paints immediately and Android never triggers an "OnyxHub isn't responding" (ANR) dialog on first launch.
- **Prevented Accidental WebView Init on Pause**: Stopped `OnyxWebViewHost.flushCookies()` and `clearSessionData()` from lazily initializing the Chromium WebView engine on the Android main thread when no web app tab was ever opened.
- **Frame-Budgeted Live Sync & Deferred Startup IPC**: Capped per-frame live event draining on Android (at most one history-sync chunk per frame) and deferred non-critical startup Binder IPC calls past the initial frames so input remains smooth during initial WhatsApp sync.
- **Single-Runner macOS CI Builds**: Combined Apple Silicon (`arm64`) and Intel (`x86_64`) macOS builds into one GitHub Actions job to avoid macOS runner capacity timeouts.

---

## v3.3.1

### Android 14–16 / HyperOS Crash, Foreground Service, WebView & Microphone Fixes
- **Fixed Reopen Crash (`winit` Event Loop)**: Stopped resetting the per-process native UI startup guard on activity exit so reopening OnyxHub after Android destroys the screen hands off cleanly to a fresh process instead of crashing with a duplicate event-loop panic, and added an on-device panic log writer for diagnostics.
- **Fixed Android 14–16 Foreground Service Crashes**: Switched `OnyxBackgroundService` to `START_NOT_STICKY`, guarded background/boot service starts and pairing keep-alive against starting foreground services while backgrounded without battery exemption, and prevented Android 15 `BOOT_COMPLETED` `dataSync` fallback crashes.
- **Fixed Teams / Web App Cleartext Redirect Errors**: Added an Android Network Security Config permitting loopback OAuth callbacks while keeping HTTPS-by-default, upgraded non-loopback `http://` WebView redirects and cleartext errors automatically to `https://`, enabled `MIXED_CONTENT_COMPATIBILITY_MODE` for SSO pages, and guarded WebView/composer window attachment on live foreground state.
- **Fixed Android 12–16 Voice Recording, Fonts & File Picker**: Switched `MediaRecorder` to the `Context`-attributed constructor on Android 12–16 (fixing HyperOS/Android 14–16 mic errors), validated system fonts with `ttf-parser` before loading them into egui, raised the Android attachment copy limit to 64 MB, and hardened the file picker callback path.

---

## v3.3.0

### Black & Red Brand Icon Across All Platforms, Android Material 3 Redesign, Security Hardening & Voice/Video Fixes
- **Black & Red OnyxHub Icon Everywhere**: Replaced the green icon with the new pitch-black and crimson-red faceted OnyxHub icon across Linux (AppImage, `.deb`, `.rpm`, `.flatpak`, `.tar.gz`, XDG desktop & system tray), Windows (embedded `.exe` icon + `.ico`), macOS (`.app` `.icns` bundle icon), Android (all mipmap densities, Material You adaptive & themed monochrome icons, round icon, and crimson notification accent), and the in-app brand emblem.
- **Android Stability & Material 3 Redesign**: Fixed Android foreground service timeout crashes, background restart loops, JNI exception handling, Activity teardown races, native composer focus/keyboard quirks, and download folder path issues. Upgraded mobile ergonomics with 44dp touch targets, Material 3 bottom navigation and switches, haptic feedback, long-press message actions, edge-to-edge scrollable bottom sheets, native Android document picker, restored mobile voice-note recording, and clean mobile-only settings.
- **Voice Recordings & Video Playback**: Verified and hardened voice-note playback and recording across Linux, Windows, macOS, and Android (including proper `AudioAttributes`, playback-speed handling, automatic media/audio player fallback, and Android MIME types for video/audio sharing and playback).
- **Security Hardening & Reliability**: Upgraded App Lock PIN storage to salted PBKDF2-HMAC-SHA256 with brute-force lockout and an opaque lock screen hiding chats underneath, hardened encrypted backups to 600,000 PBKDF2 iterations (backwards-compatible with V1 backups), enforced `0o700`/`0o600` private permissions on session databases and logs, added SHA-256 verification against `SHA256SUMS.txt` in the updater, tightened Android WebView & `FileProvider` isolation (`allowBackup="false"`, `usesCleartextTraffic="false"`, origin-scoped permissions), fixed infinite media download retries, and resolved offline send/schedule edge cases.

---

## v3.2.5

### Full Contacts & History Sync, Instant Image Loading, Desktop Unified Inbox & Beeper Favorites
- **Automatic Photo & Sticker Loading**: Images and stickers now download automatically in the background when opening or scrolling chats, recover expired CDN links automatically via WhatsApp media re-upload requests, validate decoded images cleanly, and let you tap/click any placeholder photo card to load it immediately.
- **Entire Phone Contact List & Full Message History**: Added full WhatsApp phonebook sync (`CriticalUnblockLow` snapshot with automatic retry), a searchable **Contacts & New Chat** directory (`Ctrl+M` / compose button) with **Sync from Phone**, and inline **Phone Contacts** search results on desktop and mobile. Removed the 80-message-per-chat truncation limit, requested full multi-year history sync on link, and added automatic background + scroll-to-top backward history loading for both DMs and groups.
- **Desktop Unified Inbox & Beeper-Style Favorites**: Added an integrated **All / Personal / Work / Teams** account switcher bar in the desktop chat sidebar, a persistent **ALL** button in the left rail, automatic startup focus into active WhatsApp conversations, unified multi-account syncing, one-click star buttons on desktop chat rows and conversation headers, a quick **+ Add** Favorites picker, and drag-and-drop reordering across Favorite tiles.
- **Reliability & Bug Fixes**: Added a retry cooldown for failed on-demand history requests so scrolling doesn't spam requests, prevented non-functional history buttons on empty chats, synced all connected accounts from mobile and the Contacts dialog when Unified Inbox is active, and cleaned up redundant UI branches.

---

## v3.2.0

### Stealth Online & Last Seen Privacy Controls
- **Hide Online & Last Seen Status**: Added **Hide my Online & Last Seen status** and **Always see others' Last Seen & Online** toggles in Privacy Settings. When enabled, OnyxHub uses WhatsApp's manual presence policy and stays unavailable instead of broadcasting when you come online, while still receiving and displaying other contacts' Last Seen and Online status (with a one-click server setting fix if WhatsApp Last Seen is set to Nobody).
- **Improved Last Seen Formatting**: Normalized presence contact identifiers across linked devices and included exact timestamps for older Last Seen dates.

---

## v3.1.1

### Android Microsoft Teams Post-Login Fix & Unified Inbox Improvements
- **Android Teams Post-Login Recovery**: Fixed the infinite retry loop that could leave Chromium's `"Webpage not available"` screen visible after signing into Teams, automatically recovered post-login OAuth, launcher, and custom-scheme redirects back to `https://teams.cloud.microsoft/`, enabled cleartext SSO redirect hops, normalized legacy Teams launcher URLs, and added an error recovery card with **Open Home**, **Reload**, and **Clear Cache & Retry** actions.
- **Unified Inbox (All Active Chats)**: Enabled the all-in-one Unified Inbox by default across desktop and mobile, added a dedicated **ALL** Unified Inbox button at the top of the left rail and an always-visible **All** pill on mobile, added colored account badges on unified chat rows, and upgraded the `Ctrl+I` Unified Inbox modal to display all active conversations with **All Active / Unread** filtering and search.

---

## v3.1.0

### Beeper-Style Favorites Bar, Routing Fix & Mobile Bubble Layout Fix
- **Beeper-Style Favorites Bar (Desktop & Mobile)**: Added a horizontal circular-avatar Favorites bar pinned at the top of the desktop and mobile inboxes with unread badges, active/unread accent rings, account badges, one-tap opening, and gold star indicators in the chat list. Added right-click and long-press sheet actions to star/unstar chats and move favorite avatars left or right with saved custom ordering.
- **DM Routing & Contact Identity Fix**: Removed cross-fallback between `sender_alt` and `recipient_alt` on 1:1 DM events so the user's own LID is never stamped onto another contact, enforced strict 1-to-1 `@lid <-> @s.whatsapp.net` domain-conflict guards, and added automatic startup repair for previously crossed contact links.
- **Mobile Outgoing Bubble Right-Edge Fix**: Locked conversation scroll canvas and message row widths, accounted for bubble padding and edited/reply metadata widths, and clamped long quoted reply labels so outgoing bubbles and timestamps no longer clip off the right side of the screen.

---

## v3.0.5

### Android High-DPI & Tall-Screen Scaling Fix (Poco F8 Ultra / HyperOS)
- **Live Display Metrics & Aspect Support**: Declared full multi-density and tall-screen aspect ratio (`android.max_aspect` 2.6, `supports-screens` with `anyDensity`) and wired `onConfigurationChanged` so display size, orientation, or resolution changes refresh scaling immediately.
- **Accurate High-DPI & Surface Ratio Scaling**: Queried Android `DisplayMetrics` and window-to-surface dimensions directly to prevent undersized/oversized UI on high-DPI displays (such as 1200×2608 Poco F8 Ultra screens), while keeping native composer overlays, embedded web views, and system safe-area insets pixel-aligned.
- **Expanded Display Scale Controls**: Widened Display Scale / Interface Zoom from `50%` to `200%` with mobile quick preset buttons (`85%`, `100%`, `115%`) and live auto-scale readout in Settings.

---

## v3.0.2

### Native Android Keyboard, Text Selection & Stability Fixes
- **Genuine Native Android Chat Composer**: Replaced the custom Android chat composer surface with a native Android `EditText` floating cleanly inside the message pill (`OnyxNativeComposer`), delivering native teardrop selection handles, long-press word selection, floating Cut/Copy/Paste/Select All actions, autocorrect, swipe typing, and crisp system color emojis.
- **Secondary Field IME & Clipboard Improvements**: Upgraded `OnyxImeView` and the desktop/Android clipboard bridge so search and modal fields keep selection state synced without resetting the keyboard, and support Shift/Ctrl navigation, Select All, Cut, Copy, and Paste reliably.
- **Pre-Release Audit Fixes**: Fixed dialog window bounds and dismiss/resync lifecycle when switching away from a chat or opening sheets, kept non-stale draft syncs intact across chat switches, refreshed auto-lock activity timers while typing, and prevented the Android WebView composer check from seeing a stale state.

---

## v3.0.1

### Microsoft Teams Android Login & Recovery Fix
- **Automatic `teams.cloud.microsoft` Upgrade**: Automatically upgrades any saved legacy `teams.microsoft.com` URLs to `https://teams.cloud.microsoft/` and includes `teams.cloud.microsoft` in Teams call-dialog cleanup.
- **Post-Login "Web Page Not Available" Fixes**: Kept OAuth sign-in popups alive when switching to Microsoft Authenticator (added Authenticator and Intune Company Portal `<queries>` in the Android manifest), flushed cookies on page finish, switched the WebView desktop User-Agent to Windows Chrome, intercepted Teams native-app `/dl/launcher/` traps and localhost redirects, and added automatic transient-error retries plus a dark OnyxHub recovery card with Reload/Return to Home actions.

---

## v3.0.0

### WhatsApp-Style Ticks, Stealth Per-Chat Read Receipts, Group Notifications & Polish
- **Sending Clock & Played Voice-Note Status**: Live outgoing messages now display a sending clock icon until confirmed by WhatsApp's server, and outgoing voice messages upgrade from Read to a blue microphone **Played** state once all recipients listen to them (including a dedicated **Played by** section in Message Info).
- **Message Info Timestamps for Both 1-on-1 & Group Chats**: Stored exact Delivered, Read, and Played timestamps per message (including history-sync per-user receipts), enabled Message Info for both 1-on-1 and group outgoing messages, and added remaining unread/unplayed/undelivered counts.
- **Per-Person & Stealth Read Receipts**: Choose `Default`, `Blue ticks`, or `Gray only` per conversation (chat context menu, Contact Info drawer, and mobile long-press sheet), or hide blue ticks for everyone in Settings while still receiving and seeing double colored ticks on your own sent messages (with automatic WhatsApp server read-receipt privacy checks).
- **Group Notification Names Fix**: Synced group and sender names into the background notification cache, updated cached subjects on live renames, and added on-demand live group metadata lookup so notifications no longer display raw numeric group IDs.
- **Code Review Cleanup & Bug Fixes**: Removed unused dead functions and redundant clones across modules, fixed duplicate LID/PN chat merges dropping privacy/pin/mute/folder settings, preserved group receipt timestamps across LID-to-PN resolution, handled missing IDs on send completion, and expanded automated unit test coverage.

---

## v2.7.0

### Android Web Sign-In, Chat Chimes, New Services & Code-Review Polish
- **Android Teams & Web App Sign-In Overhaul**: Added sign-in pop-up window support (Microsoft account pickers, Google OAuth, Okta/ADFS/Duo/Ping/OneLogin) with in-app and hardware Back closing popups first, allowed Microsoft Authenticator and MFA app links to open cleanly while still blocking messenger-app takeovers, flushed web login cookies immediately on app pause, matched the device's real Chrome WebView version, and replaced WebView's grey placeholder on unstarted videos.
- **Soft Incoming Open-Chat Chime**: Added a gentle two-note chime when a new message arrives in the conversation you currently have open (respecting global mute, quiet hours, chat mute, and phone ringer mode), with a toggle and test button in Settings -> Notifications.
- **One-Tap Mark All Read on Mobile**: Added a Mark All Read button right in the phone inbox header and overflow menu whenever there are unread messages.
- **Google Chat, Element (Matrix) & Custom Web CSS**: Added built-in **Google Chat** and **Element (Matrix)** web app profiles with custom vector badges, responsive Add Account picker layout, and an optional Custom CSS editor for embedded desktop web apps in Settings -> Advanced.
- **Touch Interruption & Open-Chat Accuracy Fixes**: Automatically reset interrupted Android swipes, long-presses, and photo lightbox drags when focus is lost (such as pulling down the notification shade), and fixed open-chat detection so messages arriving while locked, in Settings, or on the mobile Inbox list properly increment unread badges and trigger notifications instead of being marked read.

---

## v2.5.4

### Message Bubble Spacing Fix
- **Compact Mobile & Short-Chat Bubbles**: Fixed blank vertical space under text inside single-line bubbles (caused by mobile touch-target row height inflating inline timestamp rows) and fixed right-aligned timestamp footers stretching into remaining viewport height on short chats, plus tightened compact header rows inside media, voice, and link-preview bubbles.
- **In-Place Android Update**: Signed with the permanent OnyxHub release key so updating from `v2.5.3` to `v2.5.4` installs directly in place without uninstalling OnyxHub.

---

## v2.5.3

### Android In-Place Updates & Battery-Optimization Reliability
- **Permanent Android Signing Key**: Switched GitHub Releases from generating a throwaway signing key per build to signing every release with one persistent signing key (and auto-incrementing Android `versionCode` directly from `Cargo.toml`). After one final reinstall onto `v2.5.3`, future Android updates will install smoothly in place without uninstalling OnyxHub.
- **Accurate Battery-Optimization Detection & Prompts**: Fixed a bug where OnyxHub could misreport Android battery status as unrestricted before the Android context was cached, added an in-app warning banner and direct **App Battery Settings** shortcut (for Samsung/Xiaomi/OnePlus/Pixel OEM settings), and automatically prompted for battery exemption when enabling Background Sync.
- **Background Service Self-Recovery**: Added `AlarmManager` restart scheduling in `OnyxBackgroundService` (`onTaskRemoved`, `onTimeout`, `onDestroy`) handled by `OnyxBootReceiver` so Android stops permanently killing background sync.

---

## v2.5.2

### Media Viewer, Sizing, Send Sound & Reliability Fixes
- **Smooth Media Zoom & Swipe Gestures**: Added two-finger pinch-to-zoom, tap-centered double-tap zoom, live horizontal swipe-to-switch with adjacent photo preview and rubber-band damping, swipe-down to dismiss, cached lightbox galleries, viewport-culled filmstrips, and fixed mouse-wheel zoom over-shooting and zoom-out inertia skips.
- **Responsive Sizing & Layout Polish**: Fixed desktop/mobile modal sheet margins, filmstrip bottom clipping, narrow-screen chat bubble clamping, inline portrait photo/sticker scaling, Contact Info media grid overflow, settings row overflow, floating monitor bounds, and offscreen picker clipping.
- **Message-Sent Pop Sound**: Added a subtle outgoing message confirmation sound across desktop and Android (respecting device ringer mode) with a toggle and test button in Settings -> Notifications.
- **Android Lifecycle & Reopen Reliability**: Added a clean relaunch trampoline and native event-loop guard to prevent crashes when reopening or backgrounding OnyxHub on Android, plus safe back-navigation handling.
- **UI Glyph & Edge-Case Bug Fixes**: Replaced missing font symbols (`→`, `⌫`, `✓`, `○`, `↑`, `↓`) so no broken glyph boxes appear on desktop or Android, and hardened pairing-code and media-ID string slicing.

---

## v2.5.1

### Reliability, Media, Gestures & Keyboard Polish
- **Android Warm-Launch & Background Fixes**: Added `OnyxMainActivity` (`onNewIntent`) so sharing from other apps works even when OnyxHub is already open, hardened `OnyxBackgroundService` foreground startup/timeout handling and notification quick-reply/mark-read actions by chat JID, added unknown-app-sources permission prompting for in-app APK updates via `OnyxFileProvider`, and stabilized Activity lifecycle re-initialization across Android bridge components.
- **Media, Lightbox & Document Handling**: Preserved natural photo and sticker aspect ratios in chat bubbles without cropping distortion, prevented non-image documents from failing image texture loading, added missing-file feedback and disabled image zoom controls for video placeholders in the lightbox, prioritized opening already-cached documents before re-downloading, and added Android file-chooser opening for local files.
- **Gestures & Back Navigation**: Unified mobile back navigation top-down across overlays, sheets, search bars, contact info, and chat view; added overlay/edge guards for swipe-to-reply and swipe-to-pin/archive; eliminated stale swipe and long-press state leaks; and kept FABs/scrims properly ordered behind sheets.
- **Keyboard & IME Sync**: Synced Android soft keyboard insets and cursor offsets across mid-draft taps, `@mention` completions, quick replies, formatting markers, Tab completions, Enter-to-send, and Lock Screen passcode/biometric controls.
- **Delivery Status, Away Replies & Unified View**: Fixed 1-on-1/group read receipt progression and open-chat read syncing, excluded journal replays/open chats/self-messages from away auto-replies, scoped unified contact merging strictly to real phone JIDs and groups while aggregating unread/pin state across accounts, and polished mobile/desktop UI scaling.

---

## v2.5.0

### Major Feature Release
- **Android Inline Reply & Mark Read Notifications**: Reply directly or mark chats as read right from Android notifications (`RemoteInput` + `OnyxNotificationActionReceiver`), handled smoothly both in-app and headlessly in background sync.
- **Mobile Touch Gestures (Swipe-to-Reply, Archive & Pin)**: Swipe right on any message bubble to quote-reply, and swipe mobile chat rows left to archive or right to pin (safely preserving left-edge back navigation).
- **Fingerprint & Biometric App Lock**: Unlock OnyxHub with Android device biometrics (`OnyxBiometricHelper` + toggle in Settings -> Privacy & Security) alongside your passcode.
- **Android Share Sheet Receiver**: Share text, links, images, and files from other Android apps directly into OnyxHub (`ACTION_SEND` + chat picker modal).
- **Upgraded Shared Media, Files & Links Gallery**: Filter Contact/Group Info media, documents, and URLs with live search, cleanly wrapped document rows, and one-tap link copying.
- **Automatic Away Replies**: Configure automatic away messages during Quiet Hours (or whenever enabled) with a 30-minute per-chat cooldown for fresh 1-on-1 messages.
- **Unified Contact Merging, Nicknames & Notes Search**: Deduplicate identical contacts across linked WhatsApp accounts in Unified view with a `+N` badge and header quick-switch pill, plus search across custom nicknames and private notes.
- **One-Tap In-App Updates**: Download release updates inside Settings -> Diagnostics & About and trigger Android APK installation (via `OnyxFileProvider`) or open desktop packages directly.

---

## v2.1.0

### Search Upgrade & 16 New Features
- **Unified Search & Operators (`from:`, `has:`, `is:starred`)**: Filter messages anywhere by sender (`from:name` / `from:me`), type (`has:photo`, `has:video`, `has:media`, `has:file`, `has:link`, `has:voice`, `has:poll`, `has:location`), and starred status (`is:starred`) across message bodies, captions, file names, voice transcripts, translations, polls, and locations.
- **Upgraded In-Chat Search (`Ctrl+F`)**: Jump between matches with `↑` / `↓` (`Shift+Enter` / `Enter`), see exact match position (`2/14`), filter by category pills (`All`, `Media`, `Files`, `Links`, `Voice`, `Polls`, `Starred`), and toggle **Filter** mode to isolate hits or keep full chat context highlighted.
- **One-Tap Global Search (`Ctrl+K`) + Filter Tabs + Sidebar/Mobile Message Hits**: Dedicated Global Search buttons on desktop and Android with `All`, `Messages`, `Media`, `Links`, `Files`, and `Starred` tabs, plus inline matching message results right in the Desktop chat sidebar and Mobile unified inbox search bar.
- **Group `@mention` Autocomplete**: Type `@` in any group chat to pick members with one click/tap or `Tab`.
- **Up-Arrow Quick Edit Last Sent Message**: Press `ArrowUp` in an empty composer box to immediately edit your most recent outgoing text message.
- **Double-Click / Double-Tap to Quick-Reply**: Double-click (or double-tap on phone) any bubble to start a quoted reply (configurable in Settings).
- **`Drafts` Filter Chip & One-Click "Mark All Read"**: Jump straight to conversations with unsent drafts, and clear all unread badges in one click from the `Unread` tab.
- **Saved Messages (Note to Self) & Custom Chat Nicknames**: Open a pinned personal scratchpad chat with one click, and assign local custom nicknames/aliases per chat inside Contact/Group Info.
- **Fenced Code Blocks with Copy, Clickable Emails/Phones, Copy Link URL & Word Counter**: Multi-line ```` ```code``` ```` blocks render in a dark monospace card with a one-click **Copy** button; emails and international `+` phone numbers are clickable alongside URLs; link previews include a **Copy** button; and longer drafts display a live character & word count.
- **Scheduled Messages & Reminders Manager + Focus / Zen Mode (`Ctrl+Shift+F`)**: View, send immediately, or cancel scheduled sends and reminders in one modal, and toggle distraction-free Focus Mode with one click or `Ctrl+Shift+F`.
- **Markdown (`.md`) & JSON (`.json`) Exports, Chat Insights & Accessibility**: Export chats cleanly as `.txt`, `.md`, or `.json` (fixing the summary stub), inspect sent/received balance, peak active hour, and top emojis in Contact Info, pick 3 new Obsidian accents (**Cyber Cyan**, **Sunset Coral**, **Monochrome**), or enable **Reduce Motion** in Settings.

---

## v2.0.3

### What's New, Fixed & Optimized
- **Android Multilingual Keyboard, Dictionary & Predictions**: Added a native Android `InputConnection` bridge (`OnyxImeView`) supporting Turkish (`ç ğ ı İ ö ş ü`) and other non-English keyboards, swipe typing, live dictionary suggestions, autocorrect, next-word prediction, single-tap full emoji-cluster Backspace, tap-to-reopen keyboard, and Android system fallback fonts.
- **Android Full-Color Native Emojis**: Added `OnyxEmojiRenderer` using Android's system graphics engine so modern COLRv1 (`NotoColorEmoji`) and Samsung/OEM emojis, flags, skin tones, and ZWJ sequences render in full color everywhere.
- **Android Embedded Web Apps Fixed**: Hosted Android `WebView`s (Teams, Messenger, Telegram, Discord, Slack, Instagram, Google Messages, Custom Web Apps) in a hardware-accelerated `WindowManager` sub-window (`OnyxWebViewHost`) above the OpenGL surface with Back/Reload/Home header controls and anti-redirect protection.
- **WhatsApp & Beeper UX Polish**: Added a 180+ categorized/searchable/recent emoji picker (English & Turkish search), `:shortcode:` inline autocomplete, `+` any-emoji reactions, wrapped multi-line draft & poll emojis, Enter-for-newline toggle on phones, tap-a-message action menu on phones, floating jump-to-bottom button, unread messages divider, and Beeper-style "Direct Messages Only (Mute Groups)" mode.
- **Performance, Memory & CI Release Fixes**: Fixed GitHub Actions Android APK builds across JDK 8–21, added zero-allocation emoji/search fast-paths and conversation scroll optimization, and capped emoji/link-preview/GIF caches to keep RAM and VRAM lean.

---

## v2.0.2

### What's Fixed
- **1% Interface Zoom & Direct Numeric Input**: Interface zoom in Settings and zoom shortcuts now step cleanly in 1% increments (`70%–150%`) without skipping `100%`, and you can type an exact percentage directly.
- **Android Safe-Area & Mobile Popup Sizing**: Floating status banners and modals on phones now respect top/bottom system bar safe areas and fit narrow screens without cutting off.

---

## v2.0.1

### What's New & Fixed
- **Rebranded to OnyxHub**: Updated desktop window titles, notifications, system tray menus, backups, WhatsApp linked-device names, settings, release workflow, and Android launcher label to **OnyxHub**.
- **Full-Bleed Embedded Web Apps**: Removed the top web-app toolbar and address bar so Teams, Telegram, Discord, Slack, Messenger, Instagram, Google Messages, and custom web apps blend seamlessly with WhatsApp (right-click any account icon on the rail or press `Ctrl+R`/`F5` to reload and `Alt+Left`/`Alt+Right` to navigate).
- **Full-Color Emojis Everywhere in Chats**: Group/contact headers, group sender names, quoted reply authors, the Contact/Group Info drawer, and Split-Screen view now render full-color emojis instead of fallback boxes.
- **Code Review Reliability & Security Fixes**: Fixed outgoing poll vote double-counting, added delivery receipts for sent locations and stickers, capped poll-secret memory, scoped disappearing timers to group chats with a two-step Leave Group confirmation, hardened backup/translation/transcription error handling, and fixed Android `MediaPlayer`/`MediaRecorder` cleanup plus live playback status detection.

---

## v2.0.0

### What's New
- **Split-Screen Mode (Desktop)**: Open any second conversation side-by-side (`Ctrl+\`, the header **Split** button, or chat right-click → **Open in Split Screen**) with live messages and instant reply composer.
- **Voice-to-Text Transcription**: Click **Transcribe** on any voice note to transcribe via local `whisper-cli` or an optional Whisper API endpoint configured in Settings.
- **Live WhatsApp Polls & Voting**: Create single- or multi-choice polls from the composer `+` menu and click poll options directly inside messages to vote with live tally bars.
- **Full Group Admin Controls & Disappearing Messages**: Create new WhatsApp groups, edit group subjects and descriptions, add/remove members, promote/demote admins, copy invite links, leave groups, and set Disappearing Messages timers (`Off`, `24h`, `7d`, `90d`).
- **Status Updates, Stickers, Location & Translation**: View last 48h contact WhatsApp Status updates and post text statuses, reuse saved/received stickers from the Emoji picker's **Stickers** tab, share coordinates or parsed Google Maps links from `+`, and translate messages asynchronously via right-click → **Translate**.
- **Password-Encrypted Backups (`.obsbackup`)**: Export password-protected AES-256-GCM + PBKDF2-SHA256 archives in Settings and auto-unlock them on restore.
- **Full Android Audio & Mobile Parity**: Native Android `MediaPlayer` voice playback, `MediaRecorder` (`RECORD_AUDIO`) microphone capture, native OS notifications, plus `Alt+↑` / `Alt+↓` chat switching and per-chat notification sound overrides.

---

## v1.5.1

### What's New
- **Beeper-Style Mobile & Android Redesign (Local On-Device, Zero Matrix Server)**:
  - **Bottom Tab Bar**: Thumb-friendly navigation across **Inbox**, **Starred**, **Networks**, and **Settings** with live combined unread badges.
  - **Unified Multi-Account Inbox**: Browse conversations across all WhatsApp accounts in one feed with colored account badges, swipeable network filter pills (`All`, per-account pills, `+ Add`), search, folder chips, and a floating new-message button.
  - **Mobile Conversation & Full-Screen Info**: Streamlined mobile chat header with back navigation, clean truncation, full-screen Contact/Group Info, and tidy `+` menu tools (`Quick Replies`, `Aa Formatting`).
  - **Two-Level Mobile Settings & Screen-Fitted Modals**: Touch-friendly mobile Settings menu paired with responsive modals sized automatically for phone screens.

---

## v1.5.0

### What's New
- **Upgraded Voice Note Player**: Real 1.5x and 2.0x playback speed adjustment, click anywhere on a voice message waveform to skip ahead, and automatic sequential playback of consecutive voice messages.
- **Image Preview, Rotate & Caption Before Sending**: Attached or pasted photos (`Ctrl+V`) now open a preview card where you can inspect dimensions, rotate 90°, and write a caption before sending.
- **GIF Search Picker**: Search and send trending or keyword-matched animated GIFs directly from the composer's new **GIF** button with looping WhatsApp playback.
- **Message Text Size & Custom Chat Wallpapers**: Customize message font size (`Small`, `Normal`, `Large`, or fine slider) and set custom background wallpaper images globally or per conversation with adjustable dimming.
- **Launch on Login & Updated Shortcut Guide**: Enable automatic startup on login in **Settings → System & Tray** and inspect all current shortcuts anytime with `Ctrl+/`.

### Security & Code Quality
- **SSRF, Command & Backup Hardening**: Blocked loopback, private LAN, and metadata targets in link preview fetching (with redirects disabled), eliminated Windows shell interpolation in notifications and external links, hardened Unix `0o600` permissions on local state and exported backups, and enforced backup validation limits.
- **Clean Compiler & Linter Pass**: Boxed large live message enum variants and resolved clippy warnings across the codebase.

---

## v1.4.0

### What's New
- **Voice Message Recording & Preview**: Click the microphone icon in the chat bar to record native OGG Opus voice notes with a live animated waveform, listen back before sending, or send directly to WhatsApp.
- **Reply Straight From Notifications**: Answer incoming messages directly from native Linux desktop notification popups or inside Obsidian Chat's floating notification banners without switching chats.
- **Shared Media, Files & Links Drawer**: Open Contact or Group Info to browse every photo, video, shared document, and link exchanged in that conversation in a clean tabbed view.
- **Rich Chat Cards & Clickable Links**: Shared URLs render automatic OpenGraph title/description preview cards and open directly on click; shared locations open on a map, shared contacts show **Message** and **Copy Number** cards, and polls display their question and voting options.
- **Unified Unread Inbox (`Ctrl+I`) & Global Message Search (`Ctrl+K`)**: Browse unread chats across every WhatsApp account together with one-click Mark All Read, or search across all messages with a dedicated **Messages** tab that jumps straight to and highlights the matching message.
- **Unread Badges for Teams, Slack, Discord & Web Apps**: Embedded web apps automatically surface their live unread counts in the left account rail and main window title, plus a sleek dark right-click menu (Copy, Paste, Open/Copy Link, Back, Forward, Reload).
- **Scheduled Messages, Reminders & Quick-Reply Snippets**: Schedule messages for later (`Later`), set timed follow-up reminders from any message menu, and insert custom reusable quick replies with `/` or the snippet button.
- **Custom Chat Folders, Timed Mute & Pinned Message Banner**: Organize chats into custom sidebar folders (`Clients`, `Projects`, etc.), mute noisy chats for `1 hour`, `8 hours`, `1 week`, or `Always` with automatic unmute, and pin key messages to the top banner of any chat.
- **Privacy Blur Mode (`Ctrl+B`), Upgraded App Lock & Per-Account Sounds**: Blur chat names and messages until hovered for screen sharing, unlock App Lock with a tactile PIN keypad plus configurable inactivity auto-lock and `Ctrl+L`, and assign distinct alert tones per account.
- **Notes, Formatting Toolbar, Custom Accents, Multi-Select & Backup/Restore**: Keep private notes and view activity/contributor stats inside Contact Info, format messages with a one-click `*bold* / _italic_ / ~strike~ / \`code\`` toolbar, choose from 5 accent colors with toggleable chat wallpaper and compact sidebar density, multi-select messages for bulk copy/forward/star/delete, and export/restore everything in a single `.json` backup.

---

## v1.3.0

### What's New
- **Full-Color Emoji Support Everywhere**: Added built-in system color emoji rendering across WhatsApp messages (with jumbo WhatsApp-style emojis for 1–3 emoji-only messages), quoted replies, chat list names and previews, the 36-emoji composer picker, quick-reaction menus, and a live preview bar while typing.
- **Real Emoji Reactions & History Sync**: Message reaction pills now display the exact full-color emoji you or others reacted with (including historical reactions synced from WhatsApp) with automatic echo deduplication so your own reactions never double-count.
- **Embedded Chromium Engine on Linux for Microsoft Teams Calls**: Automatically builds and embeds a native `Qt6WebEngine` (Chromium) view inside Obsidian Chat when available on Linux for full WebRTC voice/video calls and PipeWire screen sharing in Microsoft Teams, with seamless fallback to WebKitGTK when Qt6WebEngine is absent.
- **Cleaner Native Web-App Top Bar**: Hid internal engine badges and OAuth/login URLs from built-in web apps (Teams, Telegram, Discord, Slack, Messenger, Instagram) while keeping the address bar available for Custom Web Apps.

### Bug Fixes & Reliability
- **Zero Freezes & Zero Ghost Windows**: Made embedded Chromium IPC strictly non-blocking with coalesced resize events, clean cookie flushing on exit, automatic startup crash fallback, and eliminated stray KWin/XWayland frames on KDE Plasma.
- **Smarter Single-Line Emoji Truncation**: Chat list names and message previews now truncate cleanly at exact pixel widths without splitting multi-codepoint emojis (flags, skin tones, family sequences) in half.

---

## v1.2.1

### What's New
- **Real WhatsApp Quoted Replies**: Incoming and historical quoted replies now display the original quoted message bar, and replying to a message sends a real linked WhatsApp reply to the recipient.
- **Live Incoming Reactions**: Reactions sent by contacts and group members now appear live as reaction pills on the target message and persist through the background journal.
- **Forward Messages**: Added a **Forward** option to every message's hover and right-click menu with a searchable chat picker to forward text or media to any contact or group.
- **One-Click Chat Export (`.txt`)**: Added **Export Chat (.txt)** to every chat menu to save a clean timestamped transcript directly to your Downloads folder.
- **Smooth Media Zoom & Pan**: Zoom in and out of photos in the media gallery using `Ctrl + Scroll`, trackpad pinch, double-click, header `+/-` buttons, or `Ctrl +` / `-` / `0`, and drag to pan while zoomed in.

### Bug Fixes
- **Removed Empty Row Under Caption-less Media**: Photos and videos without captions no longer render an extra empty bubble underneath; timestamps and delivery ticks sit cleanly over the media card.
- **Fixed Click-to-Open on Media**: Removed an overlapping click handler on media bubbles so clicking any photo or video opens it immediately in the gallery while preserving right-click and hover menus.

---

## v1.2.0

### What's New
- **Scrollable WhatsApp Photo & Video Gallery**: Clicking any photo or video in a WhatsApp chat now opens a full gallery viewer where you can browse all media in that conversation using the mouse wheel, left/right arrow keys, side navigation buttons, or the bottom thumbnail strip. Videos display a play badge in chats and the gallery and download/open cleanly on click.
- **Microsoft Teams Calling & Media Permissions**: Enabled WebRTC, MediaStream, MediaCapabilities, WebAudio/WebGL, autoplay, and microphone/camera/notification permissions inside the built-in web view before page load so Microsoft Teams calls initialize without "You can't receive or make calls right now" errors.
- **Zero-Loss WhatsApp Sync & Automatic Missed-Message Recovery**: Added an instant durable background message journal so incoming messages are never lost when the app is minimized, idle, or closing, plus automatic missed-message recovery from your primary phone on connect and a manual **Sync Missed & Older Messages** action in every chat menu.

### Bug Fixes & Reliability
- **Fixed Delayed & Shutdown State Saving**: Scheduled automatic wakeup repaints for debounced saves, serialized atomic state writes, and flushed pending updates cleanly on app exit.
- **Expanded WhatsApp Message Decoding**: Added handling for additional WhatsApp message types (polls v2/v3, events, media albums, group invites, interactive/button/list/template messages, orders, and products) and undecryptable-message diagnostics.
- **Video Thumbnail Persistence**: Keeps video preview thumbnails visible in chats and the gallery even after the full `.mp4` video has been downloaded.

---

## v1.1.0

### What's New
- **True In-App Embedded Web Apps (No Separate Popups)**: Microsoft Teams, Telegram, Discord, Slack, Messenger, Instagram, Google Messages, Apple Messages, and custom web apps now open directly inside the Obsidian Chat window with isolated per-account profiles, dark theme styling, and crisp vector Back, Forward, Reload, and Home controls.
- **Real WhatsApp Edit, Delete & Reactions**: Hover over any message bubble (click the `⋯` menu button) or right-click anywhere on a bubble to **Edit**, **Delete for everyone**, **Delete for me**, **React**, **Reply**, **Copy text**, **Star**, or view **Message Info** — all synced live over the WhatsApp protocol.
- **Expanded Linux Packaging**: Added native **`.deb`** (Debian/Ubuntu), **`.rpm`** (Fedora/openSUSE/RHEL), and **`.flatpak`** single-file bundles alongside Linux `.tar.gz`, AppImage, Windows, macOS (Apple Silicon & Intel), and Android APK.
- **Optional Embedded Web Apps Proxy**: Added HTTP/SOCKS5 proxy support in **Settings → Privacy & Downloads** (plus automatic system proxy detection) for embedded web apps when networks reset TLS connections.

### Bug Fixes & Polish
- **Fixed Slack Browser Compatibility**: Updated the embedded web engine's browser string dynamically to match modern Chrome so Slack and Teams load cleanly without "update your browser" blocks.
- **Fixed Account ID Collisions**: Self-heals duplicate account IDs on startup and persists ID counters past all existing accounts/chats/messages so clicking Telegram never opens another web app.
- **Fixed Missing Toolbar & Emoji Glyphs**: Replaced missing Unicode symbols in the web app toolbar and composer quick-emoji picker with crisp vector icons and readable buttons.

---

## v1.0.0

### Highlights
- **Unified Obsidian Messages Icon**: Faceted volcanic obsidian crystal chat-bubble icon with three luminous message dots shared identically across the taskbar, status bar system tray, desktop notifications, in-app badges, and Android launcher (with automatic Wayland `app_id` and desktop icon sync on Linux).
- **Full Native WhatsApp Media**: Encrypted photo, sticker, document, and voice-note upload/download with inline thumbnails, click-to-zoom lightbox, native OS file picker, drag-and-drop attachments, clipboard image paste (`Ctrl+V`), and real voice-note playback.
- **Desktop Notifications, Sound & System Tray**: Native OS message alerts, subtle chime, optional minimize-to-tray mode, live `(N) Obsidian Chat` unread window title badge, `Ctrl+K` Global Quick Switcher, and automatic GitHub Releases update checker.
- **Native Android App (`arm64`)**: Complete Android JNI bridge (clipboard, deep-link URL launcher, IME soft keyboard, safe display insets), adaptive launcher icons, and verified `apksigner` v2+v3 signed APKs.

### Reliability & Polish
- **Group Chat Names & Historical Senders**: Resolves real contact names for group participants and automatically requests on-demand phone history sync to recover missing sender names on older group messages, with distinct per-sender colors.
- **Accurate Message Status Ticks & Group Receipts**: Monotonic `Sent → Delivered → Read` progression, separated `ReadSelf` handling, per-participant group receipt tracking, hover tooltips, and a clickable **Message Info** modal.
- **Clean Window Close & Shutdown**: Clicking **X** immediately flushes state, shuts down the tray icon cleanly, and closes the app by default (with Wayland-safe opt-in minimize-to-tray in **Settings → System & Tray**).
- **Streamlined & Fast Codebase**: Cached GPU wallpaper tile, async background image/avatar decoder, debounced atomic state persistence, virtualized chat list, and ~900 lines of unused settings tabs and dead stubs removed.

---

## v0.4.0

### What's New
- **Drag-and-Drop Account Reordering**: Drag accounts up or down directly in the left account sidebar with a floating preview badge and emerald insertion indicator.
- **Quick Reorder Menus**: Added **Move Up** and **Move Down** actions to each account's right-click menu in the sidebar, plus **Up** / **Down** buttons in **Settings → Accounts**.
- **Persistent Account Order**: Custom sidebar ordering is saved automatically and restored on restart.
- **Automated Release Notes**: Added structured version notes (`CHANGELOG.md`) integrated directly into GitHub Releases.

---

## v0.3.0

### What's New
- **ZapFast Native WhatsApp Login**: Rebuilt the native WhatsApp pairing screen with a centered obsidian card, live deep-link QR code (`https://wa.me/settings/linked_devices#`), and step-by-step instructions.
- **Automatic QR Refresh & Relink**: Automatically rotates exhausted QR sessions without leaving the login screen stuck.
- **Phone Pairing Improvements**: Added live pairing-code refresh and clear error recovery during 8-character phone number pairing.
- **Silent-Socket Watchdog**: Added a background connection health monitor that detects dead sockets and reconnects automatically.

---

## v0.2.0

### What's New
- **Android APK Support (`arm64`)**: Added native Android builds (`org.obsidianchat.app`) with sandboxed local storage and signed release APKs.
- **1-Device Phone Number Pairing**: Pair WhatsApp directly on a single phone without scanning a QR code using an 8-character linking code with one-tap **Copy Code** and **Copy & Open WhatsApp**.
- **Responsive Mobile Layout**: Automatically switches to single-pane navigation on Android and narrow screens.

---

## v0.1.0

### What's New
- **Obsidian Dark UI**: Pitch-dark and OLED black multi-account desktop interface with smooth hover, click, and contact-switching animations, Accounts Overview grid, and Contact Info drawer.
- **Native Multi-Account WhatsApp**: Isolated per-account SQLite sessions, real contact names, group metadata, profile photos, live chat updates, and complete local data wipe on logout.
- **Multi-Service Isolated Web Apps**: Dedicated dark profiles with isolated cookies and storage for Microsoft Teams, Telegram, Discord, Slack, Messenger, Instagram DMs, Google Messages, Apple Messages (via BlueBubbles / Beeper / iCloud bridge), and custom web apps.
- **Multi-Platform Releases (GPL-2.0-or-later)**: Pre-built binaries for Linux (`tar.gz` and `AppImage`), Windows (`zip`), and macOS (Apple Silicon `arm64` and Intel `x86_64`).
