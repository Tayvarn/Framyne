//! Application state and behaviour, independent of how the interface is drawn.

use crate::credentials::{Vault, message as cred_message};
use crate::keys::{NamedKey, keysym_char, keysym_named};
use crate::paths;
use crate::screen::ScreenImage;
use crate::session::{FrameStore, SpawnArgs, WorkerCmd, WorkerEvent, WorkerWake, spawn};
use crate::star::{self, StarEvent};
use crate::store::{Settings, Store, ZOOM_LEVELS, default_logo_color, normalize_logo_icon};
use crate::timefmt;
use crate::update;
use crate::url;
use rune::{ColorScheme, Key, SharedWindowSpec, TextEdit, Tx, Waker, WindowHandle};
use rune_kit::SelectState;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// VNC URLs parsed from the command line before the runtime starts, connected once the app's
/// waker is installed.
static CLI_URLS: OnceLock<Vec<String>> = OnceLock::new();

/// Records the command-line connect URLs before `rune::run` starts.
pub fn set_cli_urls(urls: Vec<String>) {
    let _ = CLI_URLS.set(urls);
}

/// The form on the home screen.
pub struct Form {
    pub url: TextEdit,
    pub name: TextEdit,
    pub password: TextEdit,
    pub remember: bool,
    pub save: bool,
    pub error: String,
    /// The address text that produced `error`, so editing clears the message only when it changes.
    pub error_for: String,
}

impl Default for Form {
    fn default() -> Self {
        Form {
            url: TextEdit::new(""),
            name: TextEdit::new(""),
            password: TextEdit::new(""),
            remember: true,
            save: false,
            error: String::new(),
            error_for: String::new(),
        }
    }
}

impl Form {
    /// Clears the form back to its first-run state.
    pub fn reset(&mut self) {
        set_text(&mut self.url, "");
        set_text(&mut self.name, "");
        set_text(&mut self.password, "");
        self.error.clear();
        self.error_for.clear();
        self.save = false;
        self.remember = true;
    }
}

/// The rename dialog for a saved connection.
pub struct RenameDialog {
    /// Index of the saved connection being renamed.
    pub index: usize,
    /// The name being edited.
    pub name: TextEdit,
    /// Validation message shown under the field.
    pub error: String,
}

/// The edit logo dialog for a saved connection.
pub struct EditLogoDialog {
    /// Index of the saved connection whose tile is being edited.
    pub index: usize,
    /// Custom tile label; blank falls back to the connection's initial.
    pub icon: TextEdit,
    /// Tile background colour as 0xRRGGBB.
    pub color: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    Connecting {
        stage: String,
    },
    NeedPassword {
        error: String,
    },
    Connected {
        at: f64,
    },
    Failed {
        title: String,
        message: String,
        hint: String,
    },
}

/// State of the GitHub release update check shown in Settings → About.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateStatus {
    Idle,
    Checking,
    UpToDate { latest: String },
    Available { latest: String, url: String },
    Failed { message: String },
}

impl Status {
    /// The short status shown in the session bar.
    pub fn label(&self) -> &'static str {
        match self {
            Status::Connecting { .. } => "Connecting",
            Status::NeedPassword { .. } => "Password required",
            Status::Connected { .. } => "Connected",
            Status::Failed { .. } => "Failed",
        }
    }

    pub fn is_connected(&self) -> bool {
        matches!(self, Status::Connected { .. })
    }
}

/// Progress of the GitHub star prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StarState {
    /// The check has not run yet.
    Unchecked,
    /// `gh` is checking whether the repository is already starred.
    Checking,
    /// The user has not starred the repository; the prompt can appear.
    NotStarred,
    /// The user already starred the repository; never prompt.
    Starred,
    /// The check could not run (for example `gh` is missing or not signed in).
    Unavailable,
    /// A star request is in flight.
    Starring,
    /// The star request failed with a short reason; the prompt can retry.
    Failed(String),
}

/// A page of the Settings screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsPage {
    General,
    Appearance,
    Layout,
    Shortcuts,
    About,
}

impl SettingsPage {
    pub const ALL: [SettingsPage; 5] = [
        SettingsPage::General,
        SettingsPage::Appearance,
        SettingsPage::Layout,
        SettingsPage::Shortcuts,
        SettingsPage::About,
    ];

    pub fn id(self) -> &'static str {
        match self {
            SettingsPage::General => "general",
            SettingsPage::Appearance => "appearance",
            SettingsPage::Layout => "layout",
            SettingsPage::Shortcuts => "shortcuts",
            SettingsPage::About => "about",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            SettingsPage::General => "General",
            SettingsPage::Appearance => "Appearance",
            SettingsPage::Layout => "Layout",
            SettingsPage::Shortcuts => "Shortcuts",
            SettingsPage::About => "About",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            SettingsPage::General => "Defaults for new connections and how sessions behave.",
            SettingsPage::Appearance => "Customise the colours, fonts and motion.",
            SettingsPage::Layout => "Choose where things sit and how dense they are.",
            SettingsPage::Shortcuts => "Keyboard shortcuts available anywhere in Framyne.",
            SettingsPage::About => "Framyne and the pieces it is built from.",
        }
    }
}

pub struct Session {
    pub id: u64,
    pub title: String,
    /// Canonical URL, also the secure-store account key.
    pub url: String,
    /// `host:port` for display.
    pub display: String,
    pub host: String,
    pub port: u16,
    pub status: Status,
    /// Last password used or entered for this session.
    pub password: String,
    pub remember: bool,
    pub server_name: String,
    pub fb_w: u16,
    pub fb_h: u16,
    /// App-clock seconds when the current connection attempt started.
    pub started_at: f64,
    pub frame: Arc<Mutex<FrameStore>>,
    pub stop: Arc<AtomicBool>,
    pub cmd: Option<Sender<WorkerCmd>>,
    pub cmd_wake: Option<Arc<WorkerWake>>,
    pub pixels: Option<ScreenImage>,
    pub pixels_gen: u64,
    pub prompt: TextEdit,
    pub prompt_error: String,
    pub prompt_remember: bool,
    /// Queue keyboard focus onto the password field on the next poll.
    pub focus_prompt: bool,
    /// Queue keyboard focus onto the remote screen once it is shown.
    pub focus_stage: bool,
    /// Automatic reconnect attempts made since the last successful connection.
    pub reconnect_attempts: u32,
    /// Whether the session is showing in its own pop-out window instead of the main panel.
    pub popped: bool,
    /// Handle to the pop-out window while it is open.
    pub popout: Option<WindowHandle>,
    /// Native appearance last requested for the pop-out window.
    pub popout_scheme: Option<ColorScheme>,
}

pub struct App {
    pub store: Store,
    pub store_path: Option<PathBuf>,
    pub vault: Vault,
    pub next_id: u64,
    pub sessions: Vec<Session>,
    /// `None` shows the home launcher.
    pub active: Option<u64>,
    pub form: Form,
    /// App clock in seconds, refreshed every poll.
    pub now: f64,
    pub waker: Option<Waker>,
    ev_tx: Sender<(u64, WorkerEvent)>,
    ev_rx: Receiver<(u64, WorkerEvent)>,
    cred_tx: Sender<(u64, Option<String>, bool)>,
    cred_rx: Receiver<(u64, Option<String>, bool)>,
    /// Command-line URLs waiting for the runtime waker before they start connecting.
    pending_urls: Vec<String>,
    pub last_tick: f64,
    pub toast: Option<String>,
    pub toast_until: f64,
    /// Progress of the one-time GitHub star check and star request.
    pub star_state: StarState,
    /// Whether the user closed the star toast this run.
    pub star_dismissed: bool,
    /// True only in the real app; tests and headless scenes never launch `gh`.
    star_gh_enabled: bool,
    star_tx: Sender<StarEvent>,
    star_rx: Receiver<StarEvent>,
    /// Pointer buttons currently held on the remote stage (RFB mask bits).
    pub held_mask: u8,
    pub saved_hover: Option<usize>,
    /// Index of the hovered recent connection on the home page, if any.
    pub recent_hover: Option<usize>,
    /// Queue keyboard focus onto the address field on the next poll.
    pub focus_home: bool,
    /// Filter text for the recent-connections list on the home page.
    pub home_search: TextEdit,
    /// Index of the saved connection whose three-dot menu is open, if any.
    pub saved_menu: Option<usize>,
    /// Open rename dialog for a saved connection, if any.
    pub rename: Option<RenameDialog>,
    /// Open edit logo dialog for a saved connection, if any.
    pub edit_logo: Option<EditLogoDialog>,
    /// Whether the Settings screen is showing in the main panel.
    pub settings_open: bool,
    /// The page open on the Settings screen.
    pub settings_page: SettingsPage,
    /// Filter text in the Settings rail.
    pub settings_search: TextEdit,
    /// Open state of the Settings selects, owned here so overlays stay in sync with the store.
    pub select_scheme: SelectState,
    pub select_zoom: SelectState,
    pub select_motion: SelectState,
    pub select_side: SelectState,
    /// Native window appearance last requested from the runtime for the main window.
    pub applied_scheme: Option<ColorScheme>,
    /// Wall-clock seconds captured at poll for relative timestamps.
    pub now_unix: u64,
    /// Latest GitHub release check state for Settings → About.
    pub update: UpdateStatus,
    update_tx: Sender<Result<update::Release, String>>,
    update_rx: Receiver<Result<update::Release, String>>,
}

pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn set_text(edit: &mut TextEdit, value: &str) {
    edit.text.clear();
    edit.text.push_str(value);
    edit.anchor = edit.text.len();
    edit.focus = edit.text.len();
}

impl App {
    fn base(store_path: Option<PathBuf>, vault: Vault) -> App {
        let (ev_tx, ev_rx) = channel();
        let (cred_tx, cred_rx) = channel();
        let (update_tx, update_rx) = channel();
        let (star_tx, star_rx) = channel();
        App {
            store: Store::new(),
            store_path,
            vault,
            next_id: 1,
            sessions: Vec::new(),
            active: None,
            form: Form::default(),
            now: 0.0,
            waker: None,
            ev_tx,
            ev_rx,
            cred_tx,
            cred_rx,
            pending_urls: Vec::new(),
            last_tick: -1.0,
            toast: None,
            toast_until: 0.0,
            star_state: StarState::Unchecked,
            star_dismissed: false,
            star_gh_enabled: false,
            star_tx,
            star_rx,
            held_mask: 0,
            saved_hover: None,
            recent_hover: None,
            focus_home: true,
            home_search: TextEdit::new(""),
            saved_menu: None,
            rename: None,
            edit_logo: None,
            settings_open: false,
            settings_page: SettingsPage::General,
            settings_search: TextEdit::new(""),
            select_scheme: SelectState::new(),
            select_zoom: SelectState::new(),
            select_motion: SelectState::new(),
            select_side: SelectState::new(),
            applied_scheme: None,
            now_unix: unix_now(),
            update: UpdateStatus::Idle,
            update_tx,
            update_rx,
        }
    }

    /// Whether the dark colour scheme is active (the default).
    pub fn is_dark(&self) -> bool {
        self.store.settings.color_scheme != "light"
    }

    /// Whether open sessions are shown as tabs in a top bar instead of in the sidebar.
    pub fn top_bar_tabs(&self) -> bool {
        self.store.settings.tab_layout == "topbar"
    }

    /// The native window appearance that matches the colour scheme setting.
    pub fn window_scheme(&self) -> ColorScheme {
        if self.is_dark() {
            ColorScheme::Dark
        } else {
            ColorScheme::Light
        }
    }

    /// Loads the saved store from the platform config directory.
    pub fn boot() -> App {
        let path = paths::store_file();
        let store = paths::load_file(&path);
        let mut app = App::base(Some(path), Vault::platform());
        app.star_gh_enabled = true;
        app.store = store;
        app.form.remember = app.store.settings.remember_default;
        app.form.save = app.store.settings.save_default;
        if let Some(urls) = CLI_URLS.get() {
            app.pending_urls = urls.clone();
        }
        app
    }

    /// An app with an in-memory vault and no store file, for tests and headless scenes.
    pub fn for_test() -> App {
        App::base(None, Vault::memory())
    }

    pub fn set_waker(&mut self, waker: Waker) {
        self.waker = Some(waker);
        let pending = std::mem::take(&mut self.pending_urls);
        for url in pending {
            self.connect_known(&url, "");
        }
    }

    /// Starts a background check of GitHub Releases for the latest version.
    pub fn check_for_updates(&mut self) {
        if matches!(self.update, UpdateStatus::Checking) {
            return;
        }
        self.update = UpdateStatus::Checking;
        let tx = self.update_tx.clone();
        let waker = self.waker.clone();
        let _ = std::thread::Builder::new()
            .name("framyne-update".into())
            .spawn(move || {
                let result = update::fetch_latest();
                let _ = tx.send(result);
                if let Some(wake) = &waker {
                    wake();
                }
            });
    }

    /// Applies a finished GitHub release check.
    pub fn apply_update_result(&mut self, result: Result<update::Release, String>) {
        self.update = match result {
            Ok(release) => {
                let latest = update::normalize_version(&release.version);
                if update::is_newer(&latest, update::current_version()) {
                    UpdateStatus::Available {
                        latest,
                        url: release.url,
                    }
                } else {
                    UpdateStatus::UpToDate { latest }
                }
            }
            Err(message) => UpdateStatus::Failed { message },
        };
    }

    /// Opens the latest release's GitHub page in the browser so the user can download it.
    pub fn open_update_page(&mut self) -> bool {
        let url = match &self.update {
            UpdateStatus::Available { url, .. } => url.as_str(),
            _ => update::RELEASES_URL,
        };
        update::open_url(url)
    }

    /// Opens Tayvarn's website in the browser from Settings → About.
    pub fn open_tayvarn_website(&mut self) -> bool {
        update::open_url(update::TAYVARN_URL)
    }

    pub fn persist(&self) {
        if let Some(path) = &self.store_path {
            paths::save_file(path, &self.store);
        }
    }

    pub fn active_session(&self) -> Option<&Session> {
        let id = self.active?;
        self.sessions.iter().find(|s| s.id == id)
    }

    pub fn session(&self, id: u64) -> Option<&Session> {
        self.sessions.iter().find(|s| s.id == id)
    }

    fn session_mut(&mut self, id: u64) -> Option<&mut Session> {
        self.sessions.iter_mut().find(|s| s.id == id)
    }

    pub fn unix_now_updated(&mut self) -> u64 {
        self.now_unix = unix_now();
        self.now_unix
    }

    fn record_history(&mut self, title: &str, url: &str, ok: bool) {
        let now = unix_now();
        self.now_unix = now;
        self.store.record_history(title, url, now, ok);
        self.persist();
    }

    // ---- Home actions ----

    /// Validates the address field and opens a session when it is valid.
    pub fn submit_form(&mut self) {
        self.toast = None;
        let raw = self.form.url.text.clone();
        let parsed = match url::parse(&raw) {
            Ok(u) => u,
            Err(e) => {
                self.form.error = e.message().to_string();
                self.form.error_for = raw;
                return;
            }
        };
        let name = self.form.name.text.trim().to_string();
        let pw = self.form.password.text.clone();
        let remember = self.form.remember;
        if self.form.save {
            self.store
                .save_connection(&name, &parsed.canonical, &parsed.display);
            self.persist();
        }
        let title = if !name.is_empty() {
            name
        } else if let Some(i) = self.store.index_of_url(&parsed.canonical) {
            self.store.connections[i].name.clone()
        } else {
            parsed.display.clone()
        };
        let initial = if pw.is_empty() {
            None
        } else {
            Some(pw.clone())
        };
        let account = parsed.canonical.clone();
        let lookup = pw.is_empty();
        self.form.reset();
        self.apply_form_defaults();
        let id = self.start_session(SessionInit {
            host: parsed.host,
            port: parsed.port,
            url: parsed.canonical,
            display: parsed.display,
            title,
            password: pw,
            remember,
            initial_password: initial,
        });
        if lookup {
            self.spawn_vault_lookup(id, account, false);
        }
    }

    /// Starts a new session, selects it and returns its id.
    pub fn start_session(&mut self, init: SessionInit) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.settings_open = false;
        let frame = Arc::new(Mutex::new(FrameStore::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let session = Session {
            id,
            title: init.title,
            url: init.url,
            display: init.display,
            host: init.host,
            port: init.port,
            status: Status::Connecting {
                stage: "Starting…".to_string(),
            },
            remember: init.remember,
            password: init.password,
            server_name: String::new(),
            fb_w: 0,
            fb_h: 0,
            started_at: self.now,
            pixels: None,
            pixels_gen: 0,
            prompt: TextEdit::new(""),
            prompt_error: String::new(),
            prompt_remember: init.remember,
            focus_prompt: false,
            focus_stage: false,
            reconnect_attempts: 0,
            popped: false,
            popout: None,
            popout_scheme: None,
            frame,
            stop,
            cmd: None,
            cmd_wake: None,
        };
        self.sessions.push(session);
        self.active = Some(id);
        self.held_mask = 0;
        self.maybe_check_star();
        self.spawn_worker(id, init.initial_password);
        self.refresh_active_pixels();
        id
    }

    /// Whether the GitHub star toast should be on screen.
    pub fn star_toast_visible(&self) -> bool {
        self.sessions.len() >= 2
            && !self.star_dismissed
            && matches!(
                self.star_state,
                StarState::NotStarred | StarState::Starring | StarState::Failed(_)
            )
    }

    fn star_waker(&self) -> Box<dyn Fn() + Send + Sync> {
        let waker = self.waker.clone();
        Box::new(move || {
            if let Some(wake) = &waker {
                wake();
            }
        })
    }

    /// Starts the one-time `gh` star check once the user has two or more sessions.
    fn maybe_check_star(&mut self) {
        if self.sessions.len() < 2 || self.star_state != StarState::Unchecked {
            return;
        }
        self.star_state = StarState::Checking;
        if !self.star_gh_enabled {
            return;
        }
        let tx = self.star_tx.clone();
        star::spawn_check(tx, self.star_waker());
    }

    /// Applies a result from the background GitHub star worker.
    pub fn on_star_event(&mut self, ev: StarEvent) {
        match ev {
            StarEvent::Checked(true) => {
                self.star_state = StarState::Starred;
                self.star_dismissed = true;
            }
            StarEvent::Checked(false) => {
                if self.star_state == StarState::Checking {
                    self.star_state = StarState::NotStarred;
                }
            }
            StarEvent::CheckUnavailable => {
                if self.star_state == StarState::Checking {
                    self.star_state = StarState::Unavailable;
                }
            }
            StarEvent::Starred => {
                self.star_state = StarState::Starred;
                self.star_dismissed = true;
            }
            StarEvent::StarFailed(detail) => {
                if self.star_state == StarState::Starring {
                    self.star_state = StarState::Failed(detail);
                }
            }
        }
    }

    /// Stars the Framyne repository with `gh` in the background.
    pub fn star_repo(&mut self) {
        if matches!(
            self.star_state,
            StarState::Starring | StarState::Starred | StarState::Unavailable
        ) {
            return;
        }
        self.star_state = StarState::Starring;
        if !self.star_gh_enabled {
            return;
        }
        let tx = self.star_tx.clone();
        star::spawn_star(tx, self.star_waker());
    }

    /// Closes the GitHub star toast for the rest of this run.
    pub fn dismiss_star_toast(&mut self) {
        self.star_dismissed = true;
    }

    fn spawn_worker(&mut self, id: u64, password: Option<String>) {
        let waker = self.waker.clone();
        let tx = self.ev_tx.clone();
        let wake: Box<dyn Fn() + Send + Sync> = Box::new(move || {
            // Wakers only exist once the app is running; tests drive poll directly.
            if let Some(wake) = &waker {
                wake();
            }
        });
        let Some(s) = self.session_mut(id) else {
            return;
        };
        let (cmd, wake) = spawn(SpawnArgs {
            id,
            host: s.host.clone(),
            port: s.port,
            password,
            frame: s.frame.clone(),
            tx,
            wake,
            stop: s.stop.clone(),
        });
        s.cmd = Some(cmd);
        s.cmd_wake = wake;
    }

    /// Reconnects a failed session with the details it already has.
    pub fn retry_session(&mut self, id: u64) {
        if let Some(s) = self.session_mut(id) {
            s.reconnect_attempts = 0;
        }
        self.reconnect_session(id, "Starting…");
    }

    /// Starts a fresh connection attempt for an existing session without touching its
    /// automatic-reconnect counter.
    fn reconnect_session(&mut self, id: u64, stage: &str) {
        let now = self.now;
        let Some(s) = self.session_mut(id) else {
            return;
        };
        s.status = Status::Connecting {
            stage: stage.to_string(),
        };
        s.started_at = now;
        s.prompt_error.clear();
        let pw = if s.password.is_empty() {
            None
        } else {
            Some(s.password.clone())
        };
        self.spawn_worker(id, pw);
    }

    /// Submits the password prompt for session `id`.
    pub fn prompt_submit(&mut self, id: u64) {
        let now = self.now;
        let Some(s) = self.session_mut(id) else {
            return;
        };
        let pw = s.prompt.text.clone();
        if pw.is_empty() {
            s.prompt_error = "Enter the password for this server.".to_string();
            return;
        }
        s.password = pw.clone();
        s.remember = s.prompt_remember;
        s.prompt_error.clear();
        set_text(&mut s.prompt, "");
        s.status = Status::Connecting {
            stage: "Authenticating…".to_string(),
        };
        s.started_at = now;
        self.spawn_worker(id, Some(pw));
    }

    pub fn prompt_cancel(&mut self, id: u64) {
        self.close_session(id);
    }

    /// Whether a saved address currently has a session connecting or connected.
    pub fn is_connected_to_url(&self, canonical: &str) -> bool {
        self.sessions.iter().any(|s| {
            s.url == canonical
                && matches!(
                    s.status,
                    Status::Connecting { .. } | Status::Connected { .. }
                )
        })
    }

    pub fn connect_saved(&mut self, index: usize) {
        self.saved_menu = None;
        let Some(entry) = self.store.connections.get(index).cloned() else {
            return;
        };
        self.connect_known(&entry.url, &entry.name);
    }

    /// Disconnects every connecting or connected session for a saved connection.
    pub fn disconnect_saved(&mut self, index: usize) {
        self.saved_menu = None;
        let Some(entry) = self.store.connections.get(index).cloned() else {
            return;
        };
        let ids: Vec<u64> = self
            .sessions
            .iter()
            .filter(|s| {
                s.url == entry.url
                    && matches!(
                        s.status,
                        Status::Connecting { .. } | Status::Connected { .. }
                    )
            })
            .map(|s| s.id)
            .collect();
        for id in ids {
            self.close_session(id);
        }
    }

    pub fn connect_recent(&mut self, index: usize) {
        self.recent_hover = None;
        let Some(entry) = self.store.history.get(index).cloned() else {
            return;
        };
        let name = self
            .store
            .saved_name_for(&entry.url)
            .unwrap_or(&entry.name)
            .to_string();
        self.connect_known(&entry.url, &name);
    }

    fn connect_known(&mut self, url_text: &str, name: &str) {
        let Ok(parsed) = url::parse(url_text) else {
            return;
        };
        let account = parsed.canonical.clone();
        let title = if name.is_empty() {
            parsed.display.clone()
        } else {
            name.to_string()
        };
        self.toast = None;
        let id = self.start_session(SessionInit {
            host: parsed.host,
            port: parsed.port,
            url: parsed.canonical,
            display: parsed.display,
            title,
            password: String::new(),
            remember: true,
            initial_password: None,
        });
        self.spawn_vault_lookup(id, account, true);
    }

    /// Looks up a saved password on a helper thread so a slow OS secret store never blocks the
    /// UI or delays connecting to passwordless servers. When it lands, `poll` forwards it to the
    /// session worker (or starts an authenticated reconnect if the server already asked).
    fn spawn_vault_lookup(&self, id: u64, account: String, clear_remember: bool) {
        let vault = self.vault.clone();
        let tx = self.cred_tx.clone();
        let waker = self.waker.clone();
        let _ = std::thread::Builder::new()
            .name("framyne-vault".into())
            .spawn(move || {
                let found = vault.lookup(&account).ok().flatten();
                let _ = tx.send((id, found, clear_remember));
                if let Some(wake) = &waker {
                    wake();
                }
            });
    }

    pub fn drain_cred_results(&mut self) -> bool {
        let mut changed = false;
        while let Ok((id, found, clear_remember)) = self.cred_rx.try_recv() {
            self.apply_cred_result(id, found, clear_remember);
            changed = true;
        }
        changed
    }

    fn apply_cred_result(&mut self, id: u64, found: Option<String>, clear_remember: bool) {
        let mut new_password_for_prompt: Option<String> = None;
        let mut send_to_worker = false;
        {
            let Some(s) = self.session_mut(id) else {
                return;
            };
            match found {
                None => {
                    if s.password.is_empty()
                        && clear_remember
                        && !matches!(s.status, Status::Connected { .. })
                    {
                        s.remember = false;
                        s.prompt_remember = false;
                    }
                }
                Some(pw) => {
                    if !s.password.is_empty() || matches!(s.status, Status::Failed { .. }) {
                        return;
                    }
                    s.password = pw.clone();
                    s.remember = true;
                    s.prompt_remember = true;
                    match s.status {
                        Status::NeedPassword { .. } => {
                            s.status = Status::Connecting {
                                stage: "Authenticating…".to_string(),
                            };
                            s.prompt_error.clear();
                            set_text(&mut s.prompt, "");
                            new_password_for_prompt = Some(pw);
                        }
                        Status::Connecting { .. } => {
                            send_to_worker = true;
                        }
                        _ => {}
                    }
                }
            }
        }
        if let Some(pw) = new_password_for_prompt {
            self.spawn_worker(id, Some(pw));
        } else if send_to_worker && let Some(s) = self.session(id) {
            if let Some(tx) = &s.cmd {
                let _ = tx.send(WorkerCmd::Password(s.password.clone()));
            }
            if let Some(w) = &s.cmd_wake {
                w.wake();
            }
        }
    }

    pub fn remove_saved(&mut self, index: usize) {
        self.saved_menu = None;
        if self.store.remove_connection(index) {
            self.persist();
        }
    }

    /// Opens the rename dialog for the saved connection at `index`.
    pub fn open_rename(&mut self, index: usize) {
        self.saved_menu = None;
        let Some(entry) = self.store.connections.get(index) else {
            return;
        };
        let mut name = TextEdit::new("");
        set_text(&mut name, &entry.name);
        self.rename = Some(RenameDialog {
            index,
            name,
            error: String::new(),
        });
    }

    /// Dismisses the rename dialog without changing the saved name.
    pub fn close_rename(&mut self) {
        self.rename = None;
    }

    /// Applies the name typed in the rename dialog to the saved connection.
    pub fn submit_rename(&mut self) {
        let Some(dialog) = self.rename.as_mut() else {
            return;
        };
        let name = dialog.name.text.trim().to_string();
        if name.is_empty() {
            dialog.error = "Enter a name for this connection.".to_string();
            return;
        }
        if self.store.rename_connection(dialog.index, &name) {
            self.persist();
        }
        self.rename = None;
    }

    /// Opens the edit logo dialog for the saved connection at `index`.
    pub fn open_edit_logo(&mut self, index: usize) {
        self.saved_menu = None;
        let Some(entry) = self.store.connections.get(index) else {
            return;
        };
        let color = entry
            .color
            .unwrap_or_else(|| default_logo_color(&entry.url));
        let mut icon = TextEdit::new("");
        if let Some(custom) = &entry.icon {
            set_text(&mut icon, custom);
        }
        self.edit_logo = Some(EditLogoDialog { index, icon, color });
    }

    /// Dismisses the edit logo dialog without changing the saved connection.
    pub fn close_edit_logo(&mut self) {
        self.edit_logo = None;
    }

    /// Restores the automatic initial and default colour in the open edit logo dialog.
    pub fn reset_edit_logo(&mut self) {
        let Some(dialog) = self.edit_logo.as_ref() else {
            return;
        };
        let index = dialog.index;
        let Some(entry) = self.store.connections.get(index) else {
            return;
        };
        let color = default_logo_color(&entry.url);
        if let Some(dialog) = self.edit_logo.as_mut() {
            set_text(&mut dialog.icon, "");
            dialog.color = color;
        }
    }

    /// Applies the icon and colour in the edit logo dialog to the saved connection.
    pub fn submit_edit_logo(&mut self) {
        let Some(dialog) = self.edit_logo.as_ref() else {
            return;
        };
        let index = dialog.index;
        let Some(entry) = self.store.connections.get(index) else {
            self.edit_logo = None;
            return;
        };
        let default_color = default_logo_color(&entry.url);
        let icon = normalize_logo_icon(&dialog.icon.text);
        let color = dialog.color & 0x00ff_ffff;
        let color = (color != default_color).then_some(color);
        if self
            .store
            .set_connection_logo(index, icon.as_deref(), color)
        {
            self.persist();
        }
        self.edit_logo = None;
    }

    pub fn clear_history(&mut self) {
        self.store.clear_history();
        self.recent_hover = None;
        self.persist();
    }

    pub fn go_home(&mut self) {
        // Coming back from a session or Settings lands on Home ready to type an address;
        // clicking Home while already there leaves an in-progress form untouched.
        if self.active.is_some() || self.settings_open {
            self.focus_home = true;
        }
        self.settings_open = false;
        self.active = None;
        self.held_mask = 0;
        self.recent_hover = None;
    }

    /// Opens the home launcher with an empty form, ready to type an address.
    pub fn new_connection(&mut self) {
        self.settings_open = false;
        self.active = None;
        self.held_mask = 0;
        self.recent_hover = None;
        self.form.reset();
        self.apply_form_defaults();
        self.focus_home = true;
    }

    /// Opens the Settings screen in the main panel on `page`.
    pub fn open_settings(&mut self, page: SettingsPage) {
        if self.settings_open && self.settings_page == page {
            // Switching to the page already shown only dismisses an open select.
            self.close_selects();
            return;
        }
        self.settings_open = true;
        self.settings_page = page;
        self.settings_search = TextEdit::new("");
        self.close_selects();
        self.held_mask = 0;
        self.recent_hover = None;
        // Opening About checks GitHub straight away when the runtime waker is available.
        if page == SettingsPage::About
            && self.waker.is_some()
            && matches!(self.update, UpdateStatus::Idle)
        {
            self.check_for_updates();
        }
    }

    /// Leaves Settings and returns to the previous view.
    pub fn close_settings(&mut self) {
        self.settings_open = false;
        self.close_selects();
    }

    /// Closes every Settings select listbox.
    pub fn close_selects(&mut self) {
        self.select_scheme = SelectState::new();
        self.select_zoom = SelectState::new();
        self.select_motion = SelectState::new();
        self.select_side = SelectState::new();
    }

    /// Whether any Settings select listbox is open.
    pub fn select_open(&self) -> bool {
        self.select_scheme.is_open()
            || self.select_zoom.is_open()
            || self.select_motion.is_open()
            || self.select_side.is_open()
    }

    /// Applies the Settings defaults to the connect form's switches.
    pub fn apply_form_defaults(&mut self) {
        self.form.remember = self.store.settings.remember_default;
        self.form.save = self.store.settings.save_default;
    }

    /// Edits Settings and writes the store when persistence is available.
    pub fn update_settings(&mut self, f: impl FnOnce(&mut Settings)) {
        f(&mut self.store.settings);
        self.persist();
    }

    /// Steps the interface zoom one level up or down, clamped to `ZOOM_LEVELS`.
    fn step_zoom(&mut self, delta: i32) {
        let cur = self.store.settings.zoom;
        let idx = ZOOM_LEVELS.iter().position(|&z| z == cur).unwrap_or(1);
        let next = (idx as i32 + delta).clamp(0, ZOOM_LEVELS.len() as i32 - 1) as usize;
        let zoom = ZOOM_LEVELS[next];
        if zoom != cur {
            self.update_settings(|st| st.zoom = zoom);
        }
    }

    /// `⌘+` / `Ctrl+`: zoom the interface in one level.
    pub fn zoom_in(&mut self) {
        self.step_zoom(1);
    }

    /// `⌘-` / `Ctrl+-`: zoom the interface out one level.
    pub fn zoom_out(&mut self) {
        self.step_zoom(-1);
    }

    /// `⌘0` / `Ctrl+0`: reset the interface zoom to 100 %.
    pub fn reset_zoom(&mut self) {
        if self.store.settings.zoom != 100 {
            self.update_settings(|st| st.zoom = 100);
        }
    }

    pub fn select_session(&mut self, id: u64) {
        let connected = match self.session_mut(id) {
            Some(s) if s.status.is_connected() => {
                if !s.popped {
                    s.focus_stage = true;
                }
                true
            }
            _ => false,
        };
        if connected || self.sessions.iter().any(|s| s.id == id) {
            self.settings_open = false;
            self.active = Some(id);
            self.held_mask = 0;
            self.refresh_active_pixels();
        }
    }

    /// Disconnects and removes a session. When it was the active one, the neighbour is shown,
    /// or the home screen when no sessions remain.
    pub fn close_session(&mut self, id: u64) {
        let Some(pos) = self.sessions.iter().position(|s| s.id == id) else {
            return;
        };
        let s = self.sessions.remove(pos);
        s.stop.store(true, Ordering::Relaxed);
        if let Some(tx) = &s.cmd {
            let _ = tx.send(WorkerCmd::Disconnect);
        }
        if let Some(w) = &s.cmd_wake {
            w.wake();
        }
        if let Some(handle) = &s.popout {
            handle.close();
        }
        if self.active == Some(id) {
            self.active = if self.sessions.is_empty() {
                self.focus_home = true;
                None
            } else {
                let next = self.sessions[pos.min(self.sessions.len() - 1)].id;
                if let Some(s) = self.session_mut(next)
                    && s.status.is_connected()
                {
                    s.focus_stage = true;
                }
                Some(next)
            };
            self.held_mask = 0;
        }
        self.refresh_active_pixels();
    }

    pub fn close_active(&mut self) {
        if let Some(id) = self.active {
            self.close_session(id);
        }
    }

    // ---- Pop-out windows ----

    /// Opens a connected session in its own native window. The main panel keeps a placeholder
    /// for it and the window can be resized or taken full screen natively.
    pub fn pop_out_session(&mut self, id: u64, tx: &mut Tx) {
        let scheme = self.window_scheme();
        let Some(sess) = self.session(id) else {
            return;
        };
        if sess.popped || !matches!(sess.status, Status::Connected { .. }) {
            return;
        }
        let spec = popout_spec(id, &sess.title, sess.fb_w, sess.fb_h, scheme);
        let handle = tx.open_shared_window(spec);
        if let Some(sess) = self.session_mut(id) {
            sess.popped = true;
            sess.popout = Some(handle);
            sess.popout_scheme = Some(scheme);
            sess.focus_stage = false;
        }
        // A popped session is drawn in its own window even when it is not the main panel's
        // active session, so make sure its pixels are uploaded.
        self.refresh_active_pixels();
    }

    /// Closes a session's pop-out window and brings it back into the main panel.
    pub fn dock_session(&mut self, id: u64) {
        let active = self.active == Some(id);
        let Some(sess) = self.session_mut(id) else {
            return;
        };
        if let Some(handle) = sess.popout.take() {
            handle.close();
        }
        sess.popped = false;
        if active && sess.status.is_connected() {
            sess.focus_stage = true;
        }
        self.refresh_active_pixels();
    }

    /// Raises and focuses a session's pop-out window. Returns false when it has none.
    pub fn focus_popout(&mut self, id: u64) -> bool {
        if let Some(handle) = self.session(id).and_then(|s| s.popout.as_ref()) {
            handle.focus();
            true
        } else {
            false
        }
    }

    /// Closes a pop-out window because the session needs attention in the main window.
    fn unpop_session(&mut self, id: u64) {
        if let Some(sess) = self.session_mut(id) {
            if let Some(handle) = sess.popout.take() {
                handle.close();
            }
            sess.popped = false;
        }
    }

    // ---- Remote input ----

    pub fn send_pointer(&mut self, id: u64, mask: u8, x: u16, y: u16) {
        if let Some(s) = self.session(id) {
            if let Some(tx) = &s.cmd {
                let _ = tx.send(WorkerCmd::Pointer { mask, x, y });
            }
            if let Some(w) = &s.cmd_wake {
                w.wake();
            }
        }
    }

    pub fn send_key(&mut self, id: u64, keysym: u32, down: bool) {
        if let Some(s) = self.session(id) {
            if let Some(tx) = &s.cmd {
                let _ = tx.send(WorkerCmd::Key { keysym, down });
            }
            if let Some(w) = &s.cmd_wake {
                w.wake();
            }
        }
    }

    // ---- Worker events ----

    pub fn on_worker_event(&mut self, id: u64, ev: WorkerEvent) {
        enum Side {
            Record {
                url: String,
                title: String,
                ok: bool,
            },
            StorePw {
                url: String,
                pw: String,
            },
            Reconnect,
            Unpop,
        }
        let mut sides: Vec<Side> = Vec::new();
        let now = self.now;
        let auto_reconnect = self.store.settings.auto_reconnect;
        if let Some(s) = self.session_mut(id) {
            match ev {
                WorkerEvent::Stage { stage } => {
                    if matches!(s.status, Status::Connecting { .. }) {
                        s.status = Status::Connecting {
                            stage: stage.to_string(),
                        };
                    }
                }
                WorkerEvent::NeedPassword => {
                    s.status = Status::NeedPassword {
                        error: String::new(),
                    };
                    s.prompt_error.clear();
                    set_text(&mut s.prompt, "");
                    s.focus_prompt = true;
                    s.cmd = None;
                    s.cmd_wake = None;
                    sides.push(Side::Unpop);
                }
                WorkerEvent::AuthFailed { message } => {
                    let msg = if message.is_empty() {
                        "Authentication failed. Check the password and try again.".to_string()
                    } else {
                        message
                    };
                    s.status = Status::NeedPassword { error: msg.clone() };
                    s.prompt_error = msg;
                    set_text(&mut s.prompt, "");
                    s.focus_prompt = true;
                    s.cmd = None;
                    s.cmd_wake = None;
                    sides.push(Side::Record {
                        url: s.url.clone(),
                        title: s.title.clone(),
                        ok: false,
                    });
                    sides.push(Side::Unpop);
                }
                WorkerEvent::Ready {
                    width,
                    height,
                    name,
                } => {
                    s.status = Status::Connected { at: now };
                    s.fb_w = width;
                    s.fb_h = height;
                    s.server_name = name;
                    s.prompt_error.clear();
                    set_text(&mut s.prompt, "");
                    s.focus_stage = !s.popped;
                    s.reconnect_attempts = 0;
                    sides.push(Side::Record {
                        url: s.url.clone(),
                        title: s.title.clone(),
                        ok: true,
                    });
                    if s.remember && !s.password.is_empty() {
                        sides.push(Side::StorePw {
                            url: s.url.clone(),
                            pw: s.password.clone(),
                        });
                    }
                }
                WorkerEvent::Failed {
                    title,
                    message,
                    hint,
                } => {
                    s.status = Status::Failed {
                        title,
                        message,
                        hint,
                    };
                    s.cmd = None;
                    s.cmd_wake = None;
                    sides.push(Side::Record {
                        url: s.url.clone(),
                        title: s.title.clone(),
                        ok: false,
                    });
                    sides.push(Side::Unpop);
                }
                WorkerEvent::Closed {
                    title,
                    message,
                    hint,
                } => {
                    s.status = Status::Failed {
                        title,
                        message,
                        hint,
                    };
                    s.cmd = None;
                    s.cmd_wake = None;
                    sides.push(Side::Record {
                        url: s.url.clone(),
                        title: s.title.clone(),
                        ok: false,
                    });
                    if auto_reconnect && s.reconnect_attempts == 0 {
                        s.reconnect_attempts = 1;
                        sides.push(Side::Reconnect);
                    } else {
                        sides.push(Side::Unpop);
                    }
                }
            }
        }
        for side in sides {
            match side {
                Side::Record { url, title, ok } => self.record_history(&title, &url, ok),
                Side::Reconnect => self.reconnect_session(id, "Reconnecting…"),
                Side::Unpop => self.unpop_session(id),
                Side::StorePw { url, pw } => match self.vault.store(&url, &pw) {
                    Ok(()) => {}
                    Err(e) => {
                        if let Some(s) = self.session_mut(id) {
                            s.remember = false;
                            s.prompt_remember = false;
                        }
                        self.toast = Some(cred_message(&e));
                        self.toast_until = self.now + 6.0;
                    }
                },
            }
        }
    }

    /// Uploads the latest framebuffer for the active session and every popped-out session.
    /// Returns true when an image changed.
    pub fn refresh_active_pixels(&mut self) -> bool {
        let ids: Vec<u64> = self
            .sessions
            .iter()
            .filter(|s| s.popped || self.active == Some(s.id))
            .map(|s| s.id)
            .collect();
        let mut changed = false;
        for id in ids {
            changed |= self.refresh_session_pixels(id);
        }
        changed
    }

    fn refresh_session_pixels(&mut self, id: u64) -> bool {
        let Some(s) = self.session_mut(id) else {
            return false;
        };
        let frame = s.frame.clone();
        let existing = s.pixels.clone();
        let prev_gen = s.pixels_gen;
        let (w, h) = {
            let f = frame.lock().unwrap();
            (f.fb.w, f.fb.h)
        };
        if w == 0 || h == 0 {
            return false;
        }
        // Worker-managed tiled handles share their Pixels across clones and are patched in place
        // by the worker; the UI only adopts the grid when it first appears or after a resize.
        let worker_screen = {
            let f = frame.lock().unwrap();
            if f.screen.is_some() && existing.is_some() && prev_gen == f.generation {
                return false;
            }
            f.screen.clone().map(|screen| (screen, f.generation))
        };
        if let Some((screen, generation)) = worker_screen {
            let new_grid = existing
                .as_ref()
                .is_none_or(|cur| cur.width != screen.width || cur.height != screen.height);
            let resized = s.fb_w != w || s.fb_h != h;
            if new_grid {
                s.pixels = Some(screen);
            }
            if resized {
                s.fb_w = w;
                s.fb_h = h;
            }
            s.pixels_gen = generation;
            return new_grid || resized;
        }
        let (screen, generation) = {
            let f = frame.lock().unwrap();
            if existing.is_some() && prev_gen == f.generation {
                return false;
            }
            (ScreenImage::from_rgba(w, h, &f.fb.pixels), f.generation)
        };
        s.pixels = Some(screen);
        s.fb_w = w;
        s.fb_h = h;
        s.pixels_gen = generation;
        true
    }

    /// Drains worker events without a Rune runtime (used by the selftest mode).
    pub fn drain_events(&mut self) -> bool {
        let mut changed = false;
        if self.drain_cred_results() {
            changed = true;
        }
        while let Ok((id, ev)) = self.ev_rx.try_recv() {
            self.on_worker_event(id, ev);
            changed = true;
        }
        while let Ok(ev) = self.star_rx.try_recv() {
            self.on_star_event(ev);
            changed = true;
        }
        changed
    }

    /// Called at the start of every frame by the Rune runtime.
    pub fn poll(&mut self, t: f64, tx: &mut rune::Tx) -> bool {
        crate::session::begin_frame_publish_guard();
        self.now = t;
        let mut changed = false;
        while let Ok(result) = self.update_rx.try_recv() {
            self.apply_update_result(result);
            changed = true;
        }
        // Keep the native title bar / menus on the same dark or light appearance as the UI.
        let want_scheme = self.window_scheme();
        if self.applied_scheme != Some(want_scheme) {
            self.applied_scheme = Some(want_scheme);
            tx.set_color_scheme(want_scheme);
            changed = true;
        }
        if self.drain_cred_results() {
            changed = true;
        }
        while let Ok((id, ev)) = self.ev_rx.try_recv() {
            self.on_worker_event(id, ev);
            changed = true;
        }
        while let Ok(ev) = self.star_rx.try_recv() {
            self.on_star_event(ev);
            changed = true;
        }
        if self.toast.is_some() && t >= self.toast_until {
            self.toast = None;
            changed = true;
        }
        if self.refresh_active_pixels() {
            changed = true;
        }
        if self.focus_home && self.active.is_none() {
            self.focus_home = false;
            // Never steal focus from another field the user already clicked into.
            let elsewhere =
                self.home_search.focused || self.form.name.focused || self.form.password.focused;
            if !elsewhere {
                self.form.url.focused = true;
            }
        }
        if let Some(id) = self.active {
            let focus_prompt = self
                .session_mut(id)
                .map(|s| std::mem::take(&mut s.focus_prompt))
                .unwrap_or(false);
            if focus_prompt && let Some(sx) = self.session_mut(id) {
                sx.prompt.focused = true;
            }
            let focus_stage = match self.session_mut(id) {
                Some(s) if !s.popped => std::mem::take(&mut s.focus_stage),
                Some(_) => false,
                None => false,
            };
            if focus_stage {
                tx.focus("screen", false);
                tx.request_poll();
            }
        }
        let active_status = self.active_session().map(|s| s.status.clone());
        match active_status {
            Some(Status::Connecting { .. }) => {
                // Drive the spinner; the view reads `now` for its rotation and elapsed time.
                tx.wake_after(Duration::from_millis(16));
                changed = true;
            }
            Some(Status::NeedPassword { .. }) | Some(Status::Failed { .. }) => {}
            Some(Status::Connected { at }) => {
                // Refresh the elapsed label about once a second.
                if (t - self.last_tick).abs() >= 0.17 {
                    self.last_tick = t;
                    let _ = at;
                    changed = true;
                }
                tx.wake_after(Duration::from_millis(200));
            }
            None => {}
        }
        // A popped-out session that is reconnecting needs frames for its spinner even when the
        // main panel is showing something else.
        if self
            .sessions
            .iter()
            .any(|s| s.popped && matches!(s.status, Status::Connecting { .. }))
        {
            tx.wake_after(Duration::from_millis(16));
            changed = true;
        }
        if self.toast.is_some() {
            tx.wake_after(Duration::from_millis(500));
        }
        changed
    }

    /// Per-frame poll for a pop-out window. Shared windows do not run the main window's poll;
    /// while the main window is open its poll drives everything, and a pop-out left on its own
    /// (it keeps the app alive) keeps worker events and frames flowing through here.
    fn popout_poll(s: &mut App, t: f64, tx: &mut Tx) -> bool {
        crate::session::begin_frame_publish_guard();
        s.now = t;
        let mut changed = false;
        // Each pop-out follows the colour scheme too, including changes made while it is open.
        let want_scheme = s.window_scheme();
        if let Some(id) = tx.window_key().and_then(session_id_from_window_key) {
            let stale = match s.session_mut(id) {
                Some(sess) if sess.popout_scheme != Some(want_scheme) => {
                    sess.popout_scheme = Some(want_scheme);
                    true
                }
                _ => false,
            };
            if stale {
                tx.set_color_scheme(want_scheme);
            }
        }
        if s.drain_cred_results() {
            changed = true;
        }
        while let Ok((id, ev)) = s.ev_rx.try_recv() {
            s.on_worker_event(id, ev);
            changed = true;
        }
        while let Ok(ev) = s.star_rx.try_recv() {
            s.on_star_event(ev);
            changed = true;
        }
        if s.toast.is_some() && t >= s.toast_until {
            s.toast = None;
            changed = true;
        }
        if s.refresh_active_pixels() {
            changed = true;
        }
        if s.sessions
            .iter()
            .any(|s| s.popped && matches!(s.status, Status::Connecting { .. }))
        {
            tx.wake_after(Duration::from_millis(16));
            changed = true;
        }
        changed
    }
}

/// Frame-stage hook: when a frame's redraw scope ends, let waiting session workers publish
/// pixels that arrived during the frame once the host finishes its settle step.
pub fn after_frame_stage(e: &rune::FrameStageEvent) {
    if e.stage() == rune::FrameStage::Redraw && e.boundary() == rune::StageBoundary::End {
        crate::session::after_frame_global();
    }
}

/// The shared-window key of a session's pop-out window.
pub fn popout_key(id: u64) -> String {
    format!("session-{id}")
}

/// Recovers the session id from a pop-out window key.
pub fn session_id_from_window_key(key: &str) -> Option<u64> {
    key.strip_prefix("session-")?.parse().ok()
}

/// Initial content size for a pop-out window: the remote framebuffer at 1:1 when it fits in
/// 1280 × 800 points, otherwise scaled down to fit while keeping its aspect ratio.
pub fn popout_initial_size(fb_w: u16, fb_h: u16) -> (f32, f32) {
    let (w, h) = if fb_w > 0 && fb_h > 0 {
        (fb_w as f32, fb_h as f32)
    } else {
        (1024.0, 768.0)
    };
    let scale = (1280.0 / w).min(800.0 / h).min(1.0);
    (
        (w * scale).round().max(360.0),
        (h * scale).round().max(240.0),
    )
}

/// Specification of a session's pop-out window: the bare remote screen with its own floating
/// controls, kept alive as a peer window so closing the main window does not drop a session
/// that is being watched on its own.
pub fn popout_spec(
    id: u64,
    title: &str,
    fb_w: u16,
    fb_h: u16,
    scheme: ColorScheme,
) -> SharedWindowSpec<App> {
    let title = title.trim();
    let window_title = if title.is_empty() {
        "Framyne".to_string()
    } else {
        format!("{title} — Framyne")
    };
    SharedWindowSpec::new(
        popout_key(id),
        window_title,
        popout_initial_size(fb_w, fb_h),
        crate::ui::popout_view,
    )
    .min_size((360.0, 240.0))
    .centered()
    // A standard titled window on macOS so the traffic lights sit in the title bar instead of
    // over the remote screen. Ignored on the other platforms, which keep their native frames.
    .chrome(rune::Chrome {
        full_size_content: false,
        ..rune::Chrome::DEFAULT
    })
    .color_scheme(scheme)
    .keep_app_alive()
    .poll(App::popout_poll)
    .on_frame_stage(after_frame_stage)
    .on_close(on_popout_closed)
}

/// Runs when a pop-out window closes (its close button, Dock back, `Mod+W`, or a session that
/// needs attention). Brings the session back into the main panel.
fn on_popout_closed(s: &mut App, tx: &mut Tx) {
    let Some(id) = tx.window_key().and_then(session_id_from_window_key) else {
        return;
    };
    let mut docked = false;
    if let Some(sess) = s.session_mut(id) {
        sess.popout = None;
        if sess.popped {
            sess.popped = false;
            docked = true;
        }
    }
    if docked && s.active == Some(id) {
        if let Some(sess) = s.session_mut(id)
            && sess.status.is_connected()
        {
            sess.focus_stage = true;
        }
        s.refresh_active_pixels();
    }
}

pub struct SessionInit {
    pub host: String,
    pub port: u16,
    pub url: String,
    pub display: String,
    pub title: String,
    pub password: String,
    pub remember: bool,
    pub initial_password: Option<String>,
}

pub fn keysym_for(key: &Key) -> u32 {
    match key {
        Key::Text(s) => s
            .chars()
            .next()
            .map(|ch| keysym_char(ch as u32))
            .unwrap_or(0),
        Key::Enter => keysym_named(NamedKey::Enter),
        Key::Backspace => keysym_named(NamedKey::Backspace),
        Key::Delete => keysym_named(NamedKey::Delete),
        Key::Left => keysym_named(NamedKey::Left),
        Key::Right => keysym_named(NamedKey::Right),
        Key::Up => keysym_named(NamedKey::Up),
        Key::Down => keysym_named(NamedKey::Down),
        Key::Home => keysym_named(NamedKey::Home),
        Key::End => keysym_named(NamedKey::End),
        Key::PageUp => keysym_named(NamedKey::PageUp),
        Key::PageDown => keysym_named(NamedKey::PageDown),
        Key::Insert => keysym_named(NamedKey::Insert),
        Key::Escape => keysym_named(NamedKey::Escape),
        Key::Tab => keysym_named(NamedKey::Tab),
        Key::Function(n) => keysym_named(NamedKey::F(*n)),
        _ => 0,
    }
}

/// Formats the connected duration for display.
pub fn connected_elapsed(at: f64, now: f64) -> String {
    let secs = ((now - at).max(0.0) * 1000.0) as u64;
    timefmt::elapsed(secs)
}

// ---- Demo data for headless design renders ----

/// A demo app with saved connections and history, using the in-memory vault and no store file.
pub fn demo_app() -> App {
    let mut a = App::for_test();
    a.now = 12.0;
    a.now_unix = 1_767_225_600;
    a.store.save_connection(
        "Studio Mac",
        "vnc://studio-mac.local:5900",
        "studio-mac.local:5900",
    );
    a.store
        .save_connection("Build box", "vnc://10.0.0.4:5901", "10.0.0.4:5901");
    a.store.save_connection(
        "Lab display",
        "vnc://192.168.1.50:5900",
        "192.168.1.50:5900",
    );
    // record_history keeps the newest first, so the demo records oldest to newest.
    a.store.record_history(
        "Attic server",
        "vnc://attic.local:5900",
        a.now_unix - 6 * 86400,
        true,
    );
    a.store.record_history(
        "Workshop wall",
        "vnc://workshop.local:5902",
        a.now_unix - 3 * 86400,
        true,
    );
    a.store.record_history(
        "Build box",
        "vnc://10.0.0.4:5901",
        a.now_unix - 100_000,
        true,
    );
    a.store.record_history(
        "Office PC",
        "vnc://192.168.1.20:5900",
        a.now_unix - 4000,
        true,
    );
    a.store.record_history(
        "Lab display",
        "vnc://192.168.1.50:5900",
        a.now_unix - 5400,
        false,
    );
    a.store.record_history(
        "Studio Mac",
        "vnc://studio-mac.local:5900",
        a.now_unix - 180,
        true,
    );
    a
}

fn fill_rect(
    fb: &mut crate::framebuffer::Framebuffer,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    rgb: [u8; 3],
) {
    for yy in y..(y + h).min(fb.h as u32) {
        for xx in x..(x + w).min(fb.w as u32) {
            let at = (yy as usize * fb.w as usize + xx as usize) * 4;
            fb.pixels[at] = rgb[0];
            fb.pixels[at + 1] = rgb[1];
            fb.pixels[at + 2] = rgb[2];
            fb.pixels[at + 3] = 255;
        }
    }
}

/// Paints a plausible remote desktop into `fb`, used only by the demo scenes.
fn paint_demo_desktop(fb: &mut crate::framebuffer::Framebuffer) {
    let (w, h) = (fb.w as u32, fb.h as u32);
    for y in 0..h {
        for x in 0..w {
            let t = (x as f32 / w as f32) * 0.6 + (y as f32 / h as f32) * 0.4;
            let r = (11.0 + 18.0 * t) as u8;
            let g = (17.0 + 22.0 * t) as u8;
            let b = (32.0 + 44.0 * t) as u8;
            let at = (y as usize * w as usize + x as usize) * 4;
            fb.pixels[at] = r;
            fb.pixels[at + 1] = g;
            fb.pixels[at + 2] = b;
            fb.pixels[at + 3] = 255;
        }
    }
    // A large editor-like window.
    fill_rect(fb, 150, 80, 690, 470, [15, 23, 42]);
    fill_rect(fb, 150, 80, 690, 36, [30, 41, 59]);
    fill_rect(fb, 168, 93, 10, 10, [248, 113, 113]);
    fill_rect(fb, 186, 93, 10, 10, [251, 191, 36]);
    fill_rect(fb, 204, 93, 10, 10, [74, 222, 128]);
    fill_rect(fb, 310, 92, 180, 12, [71, 85, 105]);
    // Sidebar and code lines.
    fill_rect(fb, 150, 116, 150, 434, [17, 24, 39]);
    for i in 0..10 {
        fill_rect(
            fb,
            166,
            134 + i * 26,
            if i % 3 == 0 { 92 } else { 70 },
            8,
            [51, 65, 85],
        );
    }
    for i in 0..12 {
        let indent = 330 + ((i * 37) % 3) * 22;
        let len = 120 + ((i * 53) % 190);
        let color = if i == 4 {
            [96, 165, 250]
        } else if i == 8 {
            [125, 211, 252]
        } else {
            [71, 85, 105]
        };
        fill_rect(fb, indent, 138 + i * 30, len, 9, color);
        fill_rect(fb, 318, 138 + i * 30, 10, 9, [51, 65, 85]);
    }
    // A terminal-like window in front.
    fill_rect(fb, 560, 360, 420, 250, [8, 12, 20]);
    fill_rect(fb, 560, 360, 420, 30, [24, 33, 48]);
    fill_rect(fb, 576, 371, 120, 9, [71, 85, 105]);
    for i in 0..6 {
        let len = 110 + ((i * 67) % 220);
        let color = if i == 0 {
            [74, 222, 128]
        } else if i == 5 {
            [96, 165, 250]
        } else {
            [100, 116, 139]
        };
        fill_rect(fb, 578, 408 + i * 26, len, 8, color);
    }
    // A dock along the bottom.
    fill_rect(fb, w / 2 - 190, h - 58, 380, 44, [17, 24, 39]);
    for i in 0..7u32 {
        let c = match i {
            0 => [59, 130, 246],
            1 => [96, 165, 250],
            2 => [148, 163, 184],
            3 => [248, 113, 113],
            4 => [52, 211, 153],
            5 => [251, 191, 36],
            _ => [129, 140, 248],
        };
        fill_rect(fb, w / 2 - 172 + i * 48, h - 48, 28, 28, c);
    }
}

impl App {
    /// Adds a session without a worker, for headless design renders.
    pub fn push_demo_session(
        &mut self,
        url_text: &str,
        title: &str,
        status: Status,
        with_frame: bool,
    ) -> u64 {
        let parsed = url::parse(url_text).expect("demo url");
        let id = self.next_id;
        self.next_id += 1;
        let frame = Arc::new(Mutex::new(FrameStore::default()));
        let (mut fw, mut fh) = (0u16, 0u16);
        if with_frame {
            let mut f = frame.lock().unwrap();
            f.fb = crate::framebuffer::Framebuffer::new(1280, 800);
            paint_demo_desktop(&mut f.fb);
            f.generation = 1;
            fw = 1280;
            fh = 800;
        }
        let session = Session {
            id,
            title: title.to_string(),
            url: parsed.canonical,
            display: parsed.display,
            host: parsed.host,
            port: parsed.port,
            status,
            password: String::new(),
            remember: false,
            server_name: "TigerVNC".to_string(),
            fb_w: fw,
            fb_h: fh,
            started_at: self.now - 4.0,
            frame,
            stop: Arc::new(AtomicBool::new(false)),
            cmd: None,
            cmd_wake: None,
            pixels: None,
            pixels_gen: 0,
            prompt: TextEdit::new(""),
            prompt_error: String::new(),
            prompt_remember: true,
            focus_prompt: false,
            focus_stage: false,
            reconnect_attempts: 0,
            popped: false,
            popout: None,
            popout_scheme: None,
        };
        self.sessions.push(session);
        self.active = Some(id);
        self.refresh_active_pixels();
        id
    }
}

/// Applies a named demo scene for headless snapshots (`--scene <name>`).
pub fn demo_scene(name: &str, a: &mut App) {
    match name {
        "empty" => {
            *a = App::for_test();
            a.now = 12.0;
        }
        "connecting" => {
            *a = demo_app();
            let id = a.push_demo_session(
                "vnc://studio-mac.local:5900",
                "Studio Mac",
                Status::Connecting {
                    stage: "Negotiating security…".into(),
                },
                false,
            );
            if let Some(s) = a.session_mut(id) {
                s.started_at = 9.6;
            }
            a.now = 12.0;
        }
        "password" => {
            *a = demo_app();
            let id = a.push_demo_session(
                "vnc://studio-mac.local:5900",
                "Studio Mac",
                Status::NeedPassword {
                    error: String::new(),
                },
                false,
            );
            if let Some(s) = a.session_mut(id) {
                s.prompt_error = "Authentication failed. Check the password and try again.".into();
            }
        }
        "failed" => {
            *a = demo_app();
            a.push_demo_session(
                "vnc://10.0.0.99:5900",
                "Office PC",
                Status::Failed {
                    title: "Connection refused".into(),
                    message: "The server refused the connection on port 5900.".into(),
                    hint: "No VNC server seems to be listening there. Check the port and that the server is running.".into(),
                },
                false,
            );
        }
        "connected" => {
            *a = demo_app();
            a.push_demo_session(
                "vnc://studio-mac.local:5900",
                "Studio Mac",
                Status::Connected { at: 8.0 },
                true,
            );
            a.now = 12.0;
        }
        "light" => {
            *a = demo_app();
            a.store.settings.color_scheme = "light".into();
        }
        "light-connected" => {
            *a = demo_app();
            a.store.settings.color_scheme = "light".into();
            a.push_demo_session(
                "vnc://studio-mac.local:5900",
                "Studio Mac",
                Status::Connected { at: 8.0 },
                true,
            );
            a.now = 12.0;
        }
        "light-settings" => {
            *a = demo_app();
            a.store.settings.color_scheme = "light".into();
            a.open_settings(SettingsPage::Appearance);
        }
        "right" => {
            *a = demo_app();
            a.store.settings.sidebar_side = "right".into();
        }
        "popped" => {
            *a = demo_app();
            let id = a.push_demo_session(
                "vnc://studio-mac.local:5900",
                "Studio Mac",
                Status::Connected { at: 8.0 },
                true,
            );
            if let Some(s) = a.session_mut(id) {
                s.popped = true;
            }
            a.now = 12.0;
        }
        "multi" => {
            *a = demo_app();
            a.push_demo_session(
                "vnc://10.0.0.4:5901",
                "Build box",
                Status::Connected { at: 10.0 },
                true,
            );
            a.push_demo_session(
                "vnc://studio-mac.local:5900",
                "Studio Mac",
                Status::Connecting {
                    stage: "Authenticating…".into(),
                },
                false,
            );
            a.push_demo_session(
                "vnc://192.168.1.50:5900",
                "Lab display",
                Status::Failed {
                    title: "Could not find the server".into(),
                    message: "Could not find 192.168.1.50.".into(),
                    hint: "Check the host name and that this computer is connected to the network."
                        .into(),
                },
                false,
            );
            a.select_session(1);
            a.now = 12.0;
        }
        "top-tabs-empty" => {
            *a = demo_app();
            a.store.settings.tab_layout = "topbar".into();
        }
        "top-tabs" => {
            *a = demo_app();
            a.store.settings.tab_layout = "topbar".into();
            a.push_demo_session(
                "vnc://10.0.0.4:5901",
                "Build box",
                Status::Connected { at: 10.0 },
                true,
            );
            a.push_demo_session(
                "vnc://studio-mac.local:5900",
                "Studio Mac",
                Status::Connecting {
                    stage: "Authenticating…".into(),
                },
                false,
            );
            a.push_demo_session(
                "vnc://192.168.1.50:5900",
                "Lab display",
                Status::Failed {
                    title: "Could not find the server".into(),
                    message: "Could not find 192.168.1.50.".into(),
                    hint: "Check the host name and that this computer is connected to the network."
                        .into(),
                },
                false,
            );
            a.select_session(1);
            a.now = 12.0;
        }
        "settings" | "settings-general" => {
            *a = demo_app();
            a.open_settings(SettingsPage::General);
        }
        "settings-appearance" => {
            *a = demo_app();
            a.open_settings(SettingsPage::Appearance);
        }
        "settings-layout" => {
            *a = demo_app();
            a.open_settings(SettingsPage::Layout);
        }
        "settings-shortcuts" => {
            *a = demo_app();
            a.open_settings(SettingsPage::Shortcuts);
        }
        "settings-about" => {
            *a = demo_app();
            a.open_settings(SettingsPage::About);
        }
        _ => {
            *a = demo_app();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timefmt::relative;

    fn app_with_demo() -> App {
        let mut a = App::for_test();
        a.store.save_connection(
            "Studio Mac",
            "vnc://studio-mac.local:5900",
            "studio-mac.local:5900",
        );
        a.store
            .save_connection("Build box", "vnc://10.0.0.4:5901", "10.0.0.4:5901");
        a.store
            .record_history("Studio Mac", "vnc://studio-mac.local:5900", 100, true);
        a.store
            .record_history("Lab box", "vnc://192.168.1.50:5900", 200, false);
        a
    }

    #[test]
    fn app_new_connection_form_validates_and_reports_clear_errors() {
        let mut a = app_with_demo();
        // Invalid port.
        set_text(&mut a.form.url, "vnc://192.168.1.20:59x0");
        a.submit_form();
        assert!(a.form.error.contains("port"));
        assert!(a.sessions.is_empty());
        // Editing the address clears the error (the view's on_edit does this).
        a.form.error.clear();
        set_text(&mut a.form.url, "");
        a.submit_form();
        assert!(a.form.error.contains("vnc://"));
        assert!(a.sessions.is_empty());
        // A wrong scheme is called out specifically.
        set_text(&mut a.form.url, "rdp://host:3389");
        a.submit_form();
        assert!(a.form.error.contains("vnc://"));
        assert!(a.form.error.contains("Only vnc://"));
        assert!(a.sessions.is_empty());
    }

    #[test]
    fn app_form_submit_starts_a_session_with_parsed_address() {
        let mut a = app_with_demo();
        set_text(&mut a.form.url, "vnc://192.168.1.50");
        set_text(&mut a.form.name, "Lab box");
        set_text(&mut a.form.password, "pw");
        a.form.save = true;
        assert!(a.form.remember);
        a.submit_form();
        assert!(a.form.error.is_empty());
        assert_eq!(a.sessions.len(), 1);
        let s = &a.sessions[0];
        assert_eq!(s.title, "Lab box");
        assert_eq!(s.url, "vnc://192.168.1.50:5900");
        assert_eq!(s.port, 5900);
        assert_eq!(s.password, "pw");
        assert!(s.remember);
        assert_eq!(a.active, Some(s.id));
        // The connection is saved and appears in the store.
        let i = a
            .store
            .index_of_url("vnc://192.168.1.50:5900")
            .expect("saved");
        assert_eq!(a.store.connections[i].name, "Lab box");
        // The form was reset for the next address.
        assert!(a.form.url.text.is_empty());
        assert!(a.form.password.text.is_empty());
        assert!(!a.form.save);
    }

    #[test]
    fn app_empty_password_uses_the_vault_and_remembers() {
        let mut a = app_with_demo();
        a.vault
            .store("vnc://vault.example:5900", "from-vault")
            .unwrap();
        set_text(&mut a.form.url, "vnc://vault.example:5900");
        a.submit_form();
        // The lookup runs on a background thread so it never blocks the connect path.
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        while a.sessions[0].password.is_empty() && std::time::Instant::now() < deadline {
            a.drain_cred_results();
            std::thread::sleep(Duration::from_millis(1));
        }
        let s = &a.sessions[0];
        assert_eq!(s.password, "from-vault");
        assert!(s.remember);
    }

    #[test]
    fn app_saved_connection_opens_a_session_and_selects_it() {
        let mut a = app_with_demo();
        a.connect_saved(0);
        assert_eq!(a.sessions.len(), 1);
        let id = a.sessions[0].id;
        assert_eq!(a.active, Some(id));
        assert_eq!(a.sessions[0].title, "Studio Mac");
        assert_eq!(a.sessions[0].url, "vnc://studio-mac.local:5900");
        assert!(matches!(a.sessions[0].status, Status::Connecting { .. }));
        // A second session gets its own entry; selecting and closing behave.
        a.connect_saved(1);
        assert_eq!(a.sessions.len(), 2);
        let id2 = a.sessions[1].id;
        assert_eq!(a.active, Some(id2));
        a.go_home();
        assert_eq!(a.active, None);
        a.select_session(id);
        assert_eq!(a.active, Some(id));
        // Closing the active session returns to its neighbour.
        a.close_session(id);
        assert_eq!(a.sessions.len(), 1);
        assert_eq!(a.sessions[0].id, id2);
        assert_eq!(a.active, Some(id2));
        // Closing the last session returns home.
        a.close_session(id2);
        assert!(a.sessions.is_empty());
        assert_eq!(a.active, None);
    }

    #[test]
    fn app_saved_connection_disconnects_matching_sessions_only() {
        let mut a = app_with_demo();
        a.connect_saved(0);
        let first = a.sessions[0].id;
        a.on_worker_event(
            first,
            WorkerEvent::Ready {
                width: 64,
                height: 48,
                name: "Studio".into(),
            },
        );
        a.connect_saved(1);
        assert!(a.is_connected_to_url("vnc://studio-mac.local:5900"));
        a.disconnect_saved(0);
        assert_eq!(a.sessions.len(), 1);
        assert_eq!(a.sessions[0].title, "Build box");
        assert!(!a.is_connected_to_url("vnc://studio-mac.local:5900"));
    }

    #[test]
    fn app_removing_saved_and_clearing_history_update_the_store() {
        let mut a = app_with_demo();
        a.remove_saved(0);
        assert_eq!(a.store.connections.len(), 1);
        assert_eq!(a.store.connections[0].name, "Build box");
        a.clear_history();
        assert!(a.store.history.is_empty());
    }

    #[test]
    fn app_renaming_a_saved_connection_validates_and_updates_the_store() {
        let mut a = app_with_demo();
        a.open_rename(0);
        assert_eq!(a.saved_menu, None);
        let dialog = a.rename.as_ref().expect("rename dialog");
        assert_eq!(dialog.index, 0);
        assert_eq!(dialog.name.text, "Studio Mac");
        // A blank name is rejected and keeps the dialog open with an error.
        set_text(&mut a.rename.as_mut().unwrap().name, "   ");
        a.submit_rename();
        let dialog = a.rename.as_ref().expect("still open");
        assert!(dialog.error.contains("Enter a name"));
        assert_eq!(a.store.connections[0].name, "Studio Mac");
        // A valid name trims whitespace, updates the saved connection, and closes the dialog.
        set_text(&mut a.rename.as_mut().unwrap().name, "  Design Studio  ");
        a.submit_rename();
        assert!(a.rename.is_none());
        assert_eq!(a.store.connections[0].name, "Design Studio");
        assert_eq!(a.store.connections[0].url, "vnc://studio-mac.local:5900");
        assert_eq!(a.store.connections[1].name, "Build box");
        // Escape/cancel just closes the dialog.
        a.open_rename(1);
        a.close_rename();
        assert!(a.rename.is_none());
        assert_eq!(a.store.connections[1].name, "Build box");
        // A stale index does not panic or change anything.
        a.open_rename(99);
        assert!(a.rename.is_none());
    }

    #[test]
    fn app_edits_saved_connection_logo_and_resets_defaults() {
        let mut a = app_with_demo();
        let url = "vnc://studio-mac.local:5900";
        let default_color = default_logo_color(url);
        a.saved_menu = Some(0);
        a.open_edit_logo(0);
        assert_eq!(a.saved_menu, None);
        let dialog = a.edit_logo.as_ref().expect("edit logo dialog");
        assert_eq!(dialog.index, 0);
        assert_eq!(dialog.color, default_color);
        assert!(dialog.icon.text.is_empty());
        // Save a custom icon and colour; the logo applies by URL everywhere.
        set_text(&mut a.edit_logo.as_mut().unwrap().icon, "🚀");
        a.edit_logo.as_mut().unwrap().color = 0x123456;
        a.submit_edit_logo();
        assert!(a.edit_logo.is_none());
        assert_eq!(a.store.connections[0].icon.as_deref(), Some("🚀"));
        assert_eq!(a.store.connections[0].color, Some(0x123456));
        let logo = a.store.logo_for("Studio Mac", url);
        assert_eq!((logo.label.as_str(), logo.color), ("🚀", 0x123456));
        // Reopening shows the current custom logo; reset restores automatic values.
        a.open_edit_logo(0);
        let dialog = a.edit_logo.as_ref().unwrap();
        assert_eq!(dialog.icon.text, "🚀");
        assert_eq!(dialog.color, 0x123456);
        a.reset_edit_logo();
        let dialog = a.edit_logo.as_ref().unwrap();
        assert!(dialog.icon.text.is_empty());
        assert_eq!(dialog.color, default_color);
        a.submit_edit_logo();
        assert_eq!(a.store.connections[0].icon, None);
        assert_eq!(a.store.connections[0].color, None);
        // Cancel leaves the connection untouched, and stale indices open nothing.
        a.open_edit_logo(0);
        set_text(&mut a.edit_logo.as_mut().unwrap().icon, "X");
        a.close_edit_logo();
        assert!(a.edit_logo.is_none());
        assert_eq!(a.store.connections[0].icon, None);
        a.open_edit_logo(99);
        assert!(a.edit_logo.is_none());
    }

    #[test]
    fn app_worker_events_drive_session_status_and_history() {
        let mut a = app_with_demo();
        a.connect_saved(1);
        let id = a.sessions[0].id;
        a.now = 12.5;
        a.on_worker_event(
            id,
            WorkerEvent::Stage {
                stage: "Connecting…",
            },
        );
        assert_eq!(
            a.sessions[0].status,
            Status::Connecting {
                stage: "Connecting…".into()
            }
        );
        a.on_worker_event(id, WorkerEvent::NeedPassword);
        assert!(matches!(a.sessions[0].status, Status::NeedPassword { .. }));
        // Wrong password.
        a.on_worker_event(
            id,
            WorkerEvent::AuthFailed {
                message: "Authentication failed. Check the password and try again.".into(),
            },
        );
        match &a.sessions[0].status {
            Status::NeedPassword { error } => assert!(error.contains("Authentication failed")),
            _ => panic!("expected NeedPassword"),
        }
        assert_eq!(
            a.sessions[0].prompt_error,
            "Authentication failed. Check the password and try again."
        );
        assert!(!a.store.history[0].ok);
        assert_eq!(a.store.history[0].url, "vnc://10.0.0.4:5901");
        // Success remembers the password and records history.
        a.sessions[0].password = "right".into();
        a.sessions[0].remember = true;
        a.on_worker_event(
            id,
            WorkerEvent::Ready {
                width: 1280,
                height: 800,
                name: "Build".into(),
            },
        );
        assert_eq!(a.sessions[0].status, Status::Connected { at: 12.5 });
        assert_eq!((a.sessions[0].fb_w, a.sessions[0].fb_h), (1280, 800));
        assert!(a.store.history[0].ok);
        assert_eq!(
            a.vault.lookup("vnc://10.0.0.4:5901").unwrap().as_deref(),
            Some("right")
        );
        // A later disconnect marks the session failed and the history entry failed.
        a.on_worker_event(
            id,
            WorkerEvent::Closed {
                title: "Connection closed".into(),
                message: "closed".into(),
                hint: "Try again.".into(),
            },
        );
        assert!(matches!(a.sessions[0].status, Status::Failed { .. }));
        assert!(!a.store.history[0].ok);
        // Retry reconnects.
        a.retry_session(id);
        assert!(matches!(a.sessions[0].status, Status::Connecting { .. }));
        assert!(a.sessions[0].cmd.is_some());
    }

    #[test]
    fn app_password_prompt_submits_and_rejects_empty() {
        let mut a = app_with_demo();
        a.connect_saved(1);
        let id = a.sessions[0].id;
        a.on_worker_event(id, WorkerEvent::NeedPassword);
        a.prompt_submit(id);
        assert!(a.sessions[0].prompt_error.contains("Enter the password"));
        set_text(&mut a.sessions[0].prompt, "hunter2");
        a.sessions[0].prompt_remember = false;
        a.prompt_submit(id);
        assert_eq!(a.sessions[0].password, "hunter2");
        assert!(!a.sessions[0].remember);
        assert!(matches!(a.sessions[0].status, Status::Connecting { .. }));
        // Cancel closes the session.
        a.prompt_cancel(id);
        assert!(a.sessions.is_empty());
        assert_eq!(a.active, None);
    }

    #[test]
    fn app_records_connection_history_newest_first() {
        let mut a = app_with_demo();
        a.connect_saved(0);
        let id = a.sessions[0].id;
        a.on_worker_event(
            id,
            WorkerEvent::Ready {
                width: 800,
                height: 600,
                name: "Studio".into(),
            },
        );
        assert_eq!(a.store.history[0].url, "vnc://studio-mac.local:5900");
        assert!(a.store.history[0].ok);
        assert_eq!(a.store.history[1].url, "vnc://192.168.1.50:5900");
        assert_eq!(relative(100, 160), "1m ago");
        assert_eq!(connected_elapsed(10.0, 17.4), "0:07");
    }

    #[test]
    fn app_connect_recent_uses_the_saved_connection_name() {
        let mut a = App::for_test();
        let url = "vnc://tiny-box.taildd7242.ts.net:5999";
        a.store
            .save_connection("Tiny Box", url, "tiny-box.taildd7242.ts.net:5999");
        a.store
            .record_history("tiny-box.taildd7242.ts.net:5999", url, 100, true);
        a.connect_recent(0);
        assert_eq!(a.sessions[0].title, "Tiny Box");
        // An unsaved recent connection keeps the name recorded with its history entry.
        a.store
            .record_history("Other box", "vnc://other:5900", 200, true);
        a.connect_recent(0);
        assert_eq!(a.sessions[1].title, "Other box");
    }

    #[test]
    fn app_keysym_mapping_covers_text_and_named_keys() {
        assert_eq!(keysym_for(&Key::Text("a".into())), 0x61);
        assert_eq!(keysym_for(&Key::Text("é".into())), 0xe9);
        assert_eq!(keysym_for(&Key::Enter), 0xff0d);
        assert_eq!(keysym_for(&Key::Escape), 0xff1b);
        assert_eq!(keysym_for(&Key::Tab), 0xff09);
        assert_eq!(keysym_for(&Key::Backspace), 0xff08);
        assert_eq!(keysym_for(&Key::Left), 0xff51);
        assert_eq!(keysym_for(&Key::PageDown), 0xff56);
        assert_eq!(keysym_for(&Key::Function(5)), 0xffc2);
        assert_eq!(keysym_for(&Key::CapsLock), 0);
    }

    #[test]
    fn app_settings_defaults_flow_into_new_connections() {
        let mut a = app_with_demo();
        a.update_settings(|st| {
            st.remember_default = false;
            st.save_default = true;
            st.zoom = 120;
        });
        assert_eq!(a.store.settings.zoom, 120);
        a.new_connection();
        assert!(!a.form.remember);
        assert!(a.form.save);
        // Submitting also resets the form to the Settings defaults.
        set_text(&mut a.form.url, "vnc://fresh.example:5900");
        a.submit_form();
        assert_eq!(a.sessions.len(), 1);
        assert!(!a.form.remember);
        assert!(a.form.save);
    }

    #[test]
    fn app_update_check_reports_available_current_and_failed_states() {
        let mut a = App::for_test();
        assert_eq!(a.update, UpdateStatus::Idle);
        let url = "https://github.com/Tayvarn/Framyne/releases/tag/v99.0.0".to_string();
        a.apply_update_result(Ok(update::Release {
            version: "99.0.0".into(),
            url: url.clone(),
        }));
        assert_eq!(
            a.update,
            UpdateStatus::Available {
                latest: "99.0.0".into(),
                url
            }
        );
        a.apply_update_result(Ok(update::Release {
            version: format!("v{}", update::current_version()),
            url: update::RELEASES_URL.into(),
        }));
        assert_eq!(
            a.update,
            UpdateStatus::UpToDate {
                latest: update::current_version().into()
            }
        );
        a.apply_update_result(Err("offline".into()));
        assert_eq!(
            a.update,
            UpdateStatus::Failed {
                message: "offline".into()
            }
        );
    }

    #[test]
    fn app_settings_open_close_and_sidebar_state() {
        let mut a = app_with_demo();
        a.open_settings(SettingsPage::Appearance);
        assert!(a.settings_open);
        assert_eq!(a.settings_page, SettingsPage::Appearance);
        a.close_settings();
        assert!(!a.settings_open);
        // Connecting from saved leaves Settings and selects the session.
        a.open_settings(SettingsPage::About);
        a.connect_saved(0);
        assert!(!a.settings_open);
        assert!(a.active.is_some());
        // Going home or starting a new connection also leaves Settings.
        a.open_settings(SettingsPage::Layout);
        a.focus_home = false;
        a.go_home();
        assert!(!a.settings_open);
        assert_eq!(a.active, None);
        assert!(
            a.focus_home,
            "leaving Settings for Home focuses the address field"
        );
        a.open_settings(SettingsPage::Layout);
        a.new_connection();
        assert!(!a.settings_open);
    }

    #[test]
    fn app_auto_reconnect_retries_once_when_enabled() {
        let mut a = app_with_demo();
        a.update_settings(|st| st.auto_reconnect = true);
        a.connect_saved(0);
        let id = a.sessions[0].id;
        a.on_worker_event(
            id,
            WorkerEvent::Ready {
                width: 800,
                height: 600,
                name: "Studio".into(),
            },
        );
        assert!(matches!(a.sessions[0].status, Status::Connected { .. }));
        // A drop reconnects once automatically.
        a.on_worker_event(
            id,
            WorkerEvent::Closed {
                title: "Connection closed".into(),
                message: "closed".into(),
                hint: "Try again.".into(),
            },
        );
        assert!(matches!(a.sessions[0].status, Status::Connecting { .. }));
        assert_eq!(a.sessions[0].reconnect_attempts, 1);
        assert!(a.sessions[0].cmd.is_some());
        // A second drop before reconnecting lands on the failure screen.
        a.on_worker_event(
            id,
            WorkerEvent::Closed {
                title: "Connection closed".into(),
                message: "closed".into(),
                hint: "Try again.".into(),
            },
        );
        assert!(matches!(a.sessions[0].status, Status::Failed { .. }));
        // A manual retry and a successful connection reset the counter.
        a.retry_session(id);
        a.on_worker_event(
            id,
            WorkerEvent::Ready {
                width: 800,
                height: 600,
                name: "Studio".into(),
            },
        );
        assert_eq!(a.sessions[0].reconnect_attempts, 0);
        // With the setting off there is no automatic retry.
        a.update_settings(|st| st.auto_reconnect = false);
        a.on_worker_event(
            id,
            WorkerEvent::Closed {
                title: "Connection closed".into(),
                message: "closed".into(),
                hint: "Try again.".into(),
            },
        );
        assert!(matches!(a.sessions[0].status, Status::Failed { .. }));
    }

    #[test]
    fn app_popout_keys_and_initial_sizes() {
        assert_eq!(popout_key(7), "session-7");
        assert_eq!(session_id_from_window_key("session-7"), Some(7));
        assert_eq!(session_id_from_window_key("main"), None);
        assert_eq!(session_id_from_window_key("session-"), None);
        assert_eq!(session_id_from_window_key("session-x"), None);
        assert_eq!(popout_initial_size(1024, 768), (1024.0, 768.0));
        assert_eq!(popout_initial_size(1920, 1080), (1280.0, 720.0));
        assert_eq!(popout_initial_size(0, 0), (1024.0, 768.0));
        assert_eq!(popout_initial_size(100, 50), (360.0, 240.0));
        let spec = popout_spec(3, "Studio Mac", 1024, 768, ColorScheme::Dark);
        assert_eq!(spec.key(), "session-3");
    }

    #[test]
    fn app_pop_out_requires_connection_and_docks_back() {
        let mut a = app_with_demo();
        a.connect_saved(0);
        let id = a.sessions[0].id;
        // Connecting sessions cannot pop out yet.
        let mut tx = Tx::default();
        a.pop_out_session(id, &mut tx);
        assert!(!a.sessions[0].popped);
        assert!(a.sessions[0].popout.is_none());
        // Once connected, popping out flags the session and stores its window handle.
        a.on_worker_event(
            id,
            WorkerEvent::Ready {
                width: 1024,
                height: 768,
                name: "Studio".into(),
            },
        );
        a.pop_out_session(id, &mut tx);
        assert!(a.sessions[0].popped);
        assert_eq!(
            a.sessions[0].popout.as_ref().map(|h| h.key().to_string()),
            Some(popout_key(id))
        );
        assert!(!a.sessions[0].focus_stage);
        // Asking again while popped keeps the same handle.
        let before = a.sessions[0].popout.as_ref().unwrap().key().to_string();
        a.pop_out_session(id, &mut tx);
        assert_eq!(a.sessions[0].popout.as_ref().unwrap().key(), before);
        // Docking clears the state and returns focus to the main panel's screen.
        a.dock_session(id);
        assert!(!a.sessions[0].popped);
        assert!(a.sessions[0].popout.is_none());
        assert!(a.sessions[0].focus_stage);
        // `focus_popout` only works while a window is open.
        assert!(!a.focus_popout(id));
        // Closing a popped-out session removes it without leaving a window behind.
        a.pop_out_session(id, &mut tx);
        assert!(a.sessions[0].popout.is_some());
        a.close_session(id);
        assert!(a.sessions.is_empty());
    }

    #[test]
    fn app_popout_returns_to_main_when_session_needs_attention() {
        for ev in [
            WorkerEvent::Failed {
                title: "Connection failed".into(),
                message: "refused".into(),
                hint: "Check the address".into(),
            },
            WorkerEvent::NeedPassword,
            WorkerEvent::Closed {
                title: "Connection closed".into(),
                message: "closed".into(),
                hint: "Try again".into(),
            },
        ] {
            let mut a = app_with_demo();
            a.connect_saved(0);
            let id = a.sessions[0].id;
            a.on_worker_event(
                id,
                WorkerEvent::Ready {
                    width: 800,
                    height: 600,
                    name: "Studio".into(),
                },
            );
            let mut tx = Tx::default();
            a.pop_out_session(id, &mut tx);
            assert!(a.sessions[0].popped);
            a.on_worker_event(id, ev);
            assert!(!a.sessions[0].popped);
            assert!(a.sessions[0].popout.is_none());
        }
    }

    #[test]
    fn app_popped_session_stays_out_for_one_auto_reconnect() {
        let mut a = app_with_demo();
        a.update_settings(|st| st.auto_reconnect = true);
        a.connect_saved(0);
        let id = a.sessions[0].id;
        a.on_worker_event(
            id,
            WorkerEvent::Ready {
                width: 800,
                height: 600,
                name: "Studio".into(),
            },
        );
        let mut tx = Tx::default();
        a.pop_out_session(id, &mut tx);
        assert!(a.sessions[0].popped);
        // The first drop reconnects in the pop-out window.
        a.on_worker_event(
            id,
            WorkerEvent::Closed {
                title: "Connection closed".into(),
                message: "closed".into(),
                hint: "Try again".into(),
            },
        );
        assert!(matches!(a.sessions[0].status, Status::Connecting { .. }));
        assert!(a.sessions[0].popped);
        assert!(a.sessions[0].popout.is_some());
        // A second drop before reconnecting brings the session back to the main window.
        a.on_worker_event(
            id,
            WorkerEvent::Closed {
                title: "Connection closed".into(),
                message: "closed".into(),
                hint: "Try again".into(),
            },
        );
        assert!(matches!(a.sessions[0].status, Status::Failed { .. }));
        assert!(!a.sessions[0].popped);
        assert!(a.sessions[0].popout.is_none());
    }

    #[test]
    fn app_color_scheme_defaults_to_dark_and_maps_to_the_window_scheme() {
        let mut a = app_with_demo();
        assert_eq!(a.store.settings.color_scheme, "dark");
        assert!(a.is_dark());
        assert_eq!(a.window_scheme(), ColorScheme::Dark);
        a.update_settings(|st| st.color_scheme = "light".into());
        assert!(!a.is_dark());
        assert_eq!(a.window_scheme(), ColorScheme::Light);
        // Unknown values fall back to dark.
        a.update_settings(|st| st.color_scheme = "sepia".into());
        assert!(a.is_dark());
        // A pop-out window starts with the scheme active when it opens.
        a.update_settings(|st| st.color_scheme = "light".into());
        a.connect_saved(0);
        let id = a.sessions[0].id;
        a.on_worker_event(
            id,
            WorkerEvent::Ready {
                width: 800,
                height: 600,
                name: "Studio".into(),
            },
        );
        let mut tx = Tx::default();
        a.pop_out_session(id, &mut tx);
        assert_eq!(a.sessions[0].popout_scheme, Some(ColorScheme::Light));
    }

    #[test]
    fn app_zoom_shortcuts_step_levels_and_reset() {
        let mut a = app_with_demo();
        assert_eq!(a.store.settings.zoom, 100);
        a.zoom_in();
        assert_eq!(a.store.settings.zoom, 110);
        a.zoom_in();
        a.zoom_in();
        assert_eq!(a.store.settings.zoom, 125);
        a.zoom_in();
        assert_eq!(a.store.settings.zoom, 125);
        a.zoom_out();
        assert_eq!(a.store.settings.zoom, 120);
        a.reset_zoom();
        assert_eq!(a.store.settings.zoom, 100);
        a.zoom_out();
        a.zoom_out();
        assert_eq!(a.store.settings.zoom, 90);
        a.zoom_out();
        assert_eq!(a.store.settings.zoom, 90);
        // A zoom value outside the offered levels resumes stepping from 100 %.
        a.update_settings(|st| st.zoom = 0);
        a.zoom_in();
        assert_eq!(a.store.settings.zoom, 110);
    }

    #[test]
    fn app_star_prompt_checks_with_gh_once_two_sessions_exist() {
        let mut a = app_with_demo();
        assert_eq!(a.star_state, StarState::Unchecked);
        a.connect_saved(0);
        assert_eq!(a.star_state, StarState::Unchecked);
        assert!(!a.star_toast_visible());
        // The second session launches the one-time gh check.
        a.connect_saved(1);
        assert_eq!(a.star_state, StarState::Checking);
        assert!(!a.star_toast_visible());
        // gh reports not starred: the toast is eligible while two sessions remain.
        a.on_star_event(StarEvent::Checked(false));
        assert_eq!(a.star_state, StarState::NotStarred);
        assert!(a.star_toast_visible());
        // Closing down to one session hides it; a second session brings it back.
        let first = a.sessions[0].id;
        a.close_session(first);
        assert!(!a.star_toast_visible());
        a.connect_saved(0);
        assert!(a.star_toast_visible());
        // Dismissing keeps it hidden for the rest of this run.
        a.dismiss_star_toast();
        assert!(!a.star_toast_visible());
        a.connect_saved(1);
        assert!(!a.star_toast_visible());
        assert_eq!(a.star_state, StarState::NotStarred);
    }

    #[test]
    fn app_star_toast_never_appears_when_starred_or_check_fails() {
        // Already starred: no toast and no further checks.
        let mut a = app_with_demo();
        a.connect_saved(0);
        a.connect_saved(1);
        a.on_star_event(StarEvent::Checked(true));
        assert_eq!(a.star_state, StarState::Starred);
        assert!(!a.star_toast_visible());
        a.connect_saved(0);
        assert_eq!(a.star_state, StarState::Starred);
        assert!(!a.star_toast_visible());

        // gh missing or not signed in: the check cannot tell, so it skips the prompt.
        let mut b = app_with_demo();
        b.connect_saved(0);
        b.connect_saved(1);
        b.on_star_event(StarEvent::CheckUnavailable);
        assert_eq!(b.star_state, StarState::Unavailable);
        assert!(!b.star_toast_visible());
    }

    #[test]
    fn app_star_button_stars_and_handles_failure_and_retry() {
        let mut a = app_with_demo();
        a.connect_saved(0);
        a.connect_saved(1);
        a.on_star_event(StarEvent::Checked(false));
        a.star_repo();
        assert_eq!(a.star_state, StarState::Starring);
        assert!(a.star_toast_visible());
        // A failed request leaves the toast up with the error and a retry.
        a.on_star_event(StarEvent::StarFailed("network down".into()));
        assert_eq!(a.star_state, StarState::Failed("network down".into()));
        assert!(a.star_toast_visible());
        a.star_repo();
        assert_eq!(a.star_state, StarState::Starring);
        a.on_star_event(StarEvent::Starred);
        assert_eq!(a.star_state, StarState::Starred);
        assert!(!a.star_toast_visible());
        // Once starred, pressing again does nothing.
        a.star_repo();
        assert_eq!(a.star_state, StarState::Starred);
    }
}
