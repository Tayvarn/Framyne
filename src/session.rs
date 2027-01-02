//! One VNC session's network worker.
//!
//! Each open session runs on its own background thread. The worker resolves and connects,
//! drives the transport-agnostic [`RfbClient`] handshake, applies framebuffer rectangles to a
//! shared [`FrameStore`], and forwards pointer/key input sent over its command channel. Events
//! for the interface travel back over `tx`; the waker asks the UI to poll.

use crate::framebuffer::{DirtyRects, Framebuffer, PixelFormat};
use crate::rfb::{Event as RfbEvent, RfbClient};
use crate::screen::ScreenImage;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
#[cfg(unix)]
use std::os::fd::AsRawFd;
#[cfg(unix)]
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const HINT_NETWORK: &str = "Check that the address and port are right, that the VNC server is running, and that your network allows the connection.";

#[derive(Debug, Clone)]
pub enum WorkerCmd {
    Password(String),
    Pointer { mask: u8, x: u16, y: u16 },
    Key { keysym: u32, down: bool },
    Disconnect,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkerEvent {
    Stage {
        stage: &'static str,
    },
    /// The server wants a VNC password and none was supplied.
    NeedPassword,
    /// The supplied password was rejected.
    AuthFailed {
        message: String,
    },
    Ready {
        width: u16,
        height: u16,
        name: String,
    },
    /// The connection could not be established.
    Failed {
        title: String,
        message: String,
        hint: String,
    },
    /// An established connection ended.
    Closed {
        title: String,
        message: String,
        hint: String,
    },
}

/// The framebuffer shared between a session worker and the interface.
#[derive(Default)]
pub struct FrameStore {
    pub fb: Framebuffer,
    pub pf: PixelFormat,
    /// Incremented whenever pixels change, so the UI knows when to pick up a new image handle.
    pub generation: u64,
    /// Regions changed since the worker last patched its image, for incremental uploads.
    pub dirty: DirtyRects,
    /// The tiled streaming image handles the worker patches in place on framebuffer updates.
    pub screen: Option<ScreenImage>,
    /// Generation last published into `screen`.
    pub published_gen: u64,
}

/// While the UI is painting a frame, publishing new pixel generations to Rune's live sources
/// would leave a live wake pending at settle, which makes the CPU renderer pace the next frame
/// to the display refresh (a 16 ms delay after the update that landed mid-frame). Defer worker
/// publication until the frame ends instead; the after-frame hook wakes the workers.
const PUBLISH_IDLE: u8 = 0;
const PUBLISH_FRAME: u8 = 1;
const PUBLISH_ACTIVE: u8 = 2;
const PUBLISH_SETTLE: u8 = 3;
static PUBLISH_STATE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(PUBLISH_IDLE);
static FRAME_DEADLINE_NS: AtomicU64 = AtomicU64::new(0);
static SETTLE_DEADLINE_NS: AtomicU64 = AtomicU64::new(0);

fn monotonic_ns() -> u64 {
    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    ORIGIN.get_or_init(Instant::now).elapsed().as_nanos() as u64
}

/// Marks the start of a UI frame; waits for any in-flight worker pixel publish to finish so a
/// live-source wake can never land mid-frame (which would schedule a 16 ms display-refresh
/// backoff before the next frame).
pub fn begin_frame_publish_guard() {
    let deadline = monotonic_ns().saturating_add(50_000_000);
    FRAME_DEADLINE_NS.store(deadline, Ordering::Release);
    loop {
        match PUBLISH_STATE.compare_exchange(
            PUBLISH_IDLE,
            PUBLISH_FRAME,
            Ordering::AcqRel,
            Ordering::Acquire,
        ) {
            Ok(_) => return,
            Err(PUBLISH_ACTIVE) => std::hint::spin_loop(),
            Err(PUBLISH_SETTLE) => {
                let _ = PUBLISH_STATE.compare_exchange(
                    PUBLISH_SETTLE,
                    PUBLISH_FRAME,
                    Ordering::AcqRel,
                    Ordering::Acquire,
                );
                return;
            }
            Err(_) => return,
        }
    }
}

/// Called at the end of a frame's redraw scope (just before settle): workers wait briefly for
/// settle to finish, then publish pending pixels outside the frame.
pub fn arm_post_frame_settle() {
    let deadline = monotonic_ns().saturating_add(2_000_000);
    SETTLE_DEADLINE_NS.store(deadline, Ordering::Release);
    let _ = PUBLISH_STATE.compare_exchange(
        PUBLISH_FRAME,
        PUBLISH_SETTLE,
        Ordering::AcqRel,
        Ordering::Acquire,
    );
    wake_pending_workers();
}

fn begin_publish() -> bool {
    loop {
        match PUBLISH_STATE.load(Ordering::Acquire) {
            PUBLISH_IDLE => {
                if PUBLISH_STATE
                    .compare_exchange(
                        PUBLISH_IDLE,
                        PUBLISH_ACTIVE,
                        Ordering::AcqRel,
                        Ordering::Acquire,
                    )
                    .is_ok()
                {
                    return true;
                }
            }
            PUBLISH_SETTLE => {
                let deadline = SETTLE_DEADLINE_NS.load(Ordering::Acquire);
                let now = monotonic_ns();
                if now < deadline {
                    let remaining = Duration::from_nanos(deadline - now);
                    if remaining > Duration::from_micros(80) {
                        std::thread::sleep(remaining - Duration::from_micros(80));
                    }
                    while monotonic_ns() < deadline {
                        if PUBLISH_STATE.load(Ordering::Acquire) != PUBLISH_SETTLE {
                            break;
                        }
                        std::thread::yield_now();
                    }
                }
                if PUBLISH_STATE
                    .compare_exchange(
                        PUBLISH_SETTLE,
                        PUBLISH_ACTIVE,
                        Ordering::AcqRel,
                        Ordering::Acquire,
                    )
                    .is_ok()
                {
                    return true;
                }
            }
            PUBLISH_FRAME => {
                if monotonic_ns() >= FRAME_DEADLINE_NS.load(Ordering::Acquire)
                    && PUBLISH_STATE
                        .compare_exchange(
                            PUBLISH_FRAME,
                            PUBLISH_ACTIVE,
                            Ordering::AcqRel,
                            Ordering::Acquire,
                        )
                        .is_ok()
                {
                    return true;
                }
                return false;
            }
            _ => return false,
        }
    }
}

fn end_publish() {
    PUBLISH_STATE.store(PUBLISH_IDLE, Ordering::Release);
}

/// Publishes the worker's latest framebuffer into its tiled streaming handles, patching only
/// dirty regions when possible. Returns `true` when the handle grid was created or resized (the
/// UI needs a commit to adopt it); later patches wake the live lane on their own.
fn publish_frame(store: &mut FrameStore, scratch: &mut Vec<u8>) -> bool {
    let (w, h) = (store.fb.w, store.fb.h);
    if w == 0 || h == 0 {
        store.dirty.clear();
        return false;
    }
    if store.dirty.rects.is_empty() && !store.dirty.full {
        store.dirty.mark_full();
    }
    let resized = store
        .screen
        .as_ref()
        .is_none_or(|screen| screen.width != w || screen.height != h);
    if resized {
        store.screen = Some(ScreenImage::from_rgba(w, h, &store.fb.pixels));
        store.dirty.clear();
        store.published_gen = store.generation;
        return true;
    }
    if let Some(screen) = &store.screen {
        screen.patch(&store.fb.pixels, &store.dirty, scratch);
    }
    store.dirty.clear();
    store.published_gen = store.generation;
    false
}

/// Publishes the worker's pending framebuffer generation if the UI is not mid-frame. Returns
/// whether a new tile grid was created (the UI needs a commit to adopt it).
fn flush_dirty(args: &SpawnArgs, scratch: &mut Vec<u8>, pending: &AtomicBool) -> bool {
    if !begin_publish() {
        return false;
    }
    let result = {
        let mut guard = args.frame.lock().unwrap();
        let f = &mut *guard;
        if f.generation == f.published_gen {
            pending.store(false, Ordering::Release);
            false
        } else {
            let fresh = publish_frame(f, scratch);
            pending.store(false, Ordering::Release);
            fresh
        }
    };
    end_publish();
    result
}

/// Wakes a session worker blocked in `poll(2)` when a UI input command arrives.
pub struct WorkerWake {
    #[cfg(unix)]
    tx: UnixStream,
    pending: Arc<AtomicBool>,
}

impl WorkerWake {
    pub fn wake(&self) {
        #[cfg(unix)]
        {
            use std::io::Write;
            let mut s = &self.tx;
            let _ = s.write(&[1]);
        }
    }
}

static WORKER_REGISTRY: Mutex<Vec<std::sync::Weak<WorkerWake>>> = Mutex::new(Vec::new());

pub fn register_worker(wake: &Arc<WorkerWake>) {
    let mut registry = WORKER_REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
    registry.retain(|w| w.strong_count() > 0);
    registry.push(Arc::downgrade(wake));
}

fn wake_pending_workers() {
    let registry = WORKER_REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
    for weak in registry.iter() {
        if let Some(wake) = weak.upgrade()
            && wake.pending.load(Ordering::Acquire)
        {
            wake.wake();
        }
    }
}

#[cfg(unix)]
type WakeRx = UnixStream;
#[cfg(not(unix))]
type WakeRx = ();

pub struct SpawnArgs {
    pub id: u64,
    pub host: String,
    pub port: u16,
    /// Initial password, if one is known. `None` lets the server ask.
    pub password: Option<String>,
    pub frame: Arc<Mutex<FrameStore>>,
    pub tx: Sender<(u64, WorkerEvent)>,
    pub wake: Box<dyn Fn() + Send + Sync>,
    pub stop: Arc<AtomicBool>,
}

struct Emit<'a> {
    id: u64,
    tx: &'a Sender<(u64, WorkerEvent)>,
    wake: &'a (dyn Fn() + Send + Sync),
}

impl Emit<'_> {
    fn send(&self, ev: WorkerEvent) {
        let _ = self.tx.send((self.id, ev));
        (self.wake)();
    }
}

/// Starts a session worker and returns the command channel and wake handle for it.
pub fn spawn(args: SpawnArgs) -> (Sender<WorkerCmd>, Option<Arc<WorkerWake>>) {
    let (cmd_tx, cmd_rx) = channel();
    let display = format!("{}:{}", args.host, args.port);
    let pending = Arc::new(AtomicBool::new(false));
    #[cfg(unix)]
    let (wake_rx, wake_tx): (Option<UnixStream>, Option<Arc<WorkerWake>>) = match UnixStream::pair()
    {
        Ok((rx, tx)) => {
            let _ = rx.set_nonblocking(true);
            let _ = tx.set_nonblocking(true);
            let wake = Arc::new(WorkerWake {
                tx,
                pending: pending.clone(),
            });
            register_worker(&wake);
            (Some(rx), Some(wake))
        }
        Err(_) => (None, None),
    };
    #[cfg(not(unix))]
    let (wake_rx, wake_tx): (Option<WakeRx>, Option<Arc<WorkerWake>>) = (None, None);
    let _ = std::thread::Builder::new()
        .name("framyne-rfb".into())
        .spawn(move || run(args, cmd_rx, display, wake_rx, pending));
    (cmd_tx, wake_tx)
}

/// After a frame's redraw scope ends, let waiting workers publish once the frame has settled.
pub fn after_frame_global() {
    arm_post_frame_settle();
}

fn failure(title: &str, message: String, hint: &str) -> WorkerEvent {
    WorkerEvent::Failed {
        title: title.to_string(),
        message,
        hint: hint.to_string(),
    }
}

fn closed(title: &str, message: String, hint: &str) -> WorkerEvent {
    WorkerEvent::Closed {
        title: title.to_string(),
        message,
        hint: hint.to_string(),
    }
}

/// Maps a handshake-level RFB failure message onto a title, message and hint.
fn classify_rfb_failure(message: String) -> WorkerEvent {
    if message.starts_with("Authentication failed") {
        return WorkerEvent::AuthFailed { message };
    }
    if message.contains("RFB protocol banner") || message.contains("RFB version") {
        return failure(
            "Not a VNC server",
            message,
            "The address answered, but it does not speak VNC. Check the port: VNC usually listens on 5900 or 5901.",
        );
    }
    if message.starts_with("The server refused the connection") {
        return failure(
            "Server refused the connection",
            message,
            "The server turned the connection away before sharing a desktop. Check its settings and access control list.",
        );
    }
    if message.contains("security type") {
        return failure(
            "Unsupported security",
            message,
            "Framyne supports passwordless and VNC Authentication servers. Enable one of those on the server.",
        );
    }
    if message.contains("pixel format") {
        return failure(
            "Unsupported display format",
            message,
            "Ask the server administrator to use a 32-bit true-colour desktop.",
        );
    }
    if message.contains("desktop size") {
        return failure(
            "Empty desktop",
            message,
            "The server connected but reported a desktop with no size. Check the server's display settings.",
        );
    }
    if message.contains("encoding") {
        return failure(
            "Unsupported encoding",
            message,
            "The server sent the desktop in a compressed format Framyne cannot decode. Disable compression on the server.",
        );
    }
    failure("Connection failed", message, HINT_NETWORK)
}

fn connect_failure(host: &str, port: u16, err: Option<&std::io::Error>) -> WorkerEvent {
    use std::io::ErrorKind;
    match err.map(|e| e.kind()) {
        Some(ErrorKind::ConnectionRefused) => failure(
            "Connection refused",
            format!("The server refused the connection on port {port}."),
            "No VNC server seems to be listening there. Check the port and that the server is running.",
        ),
        Some(ErrorKind::TimedOut) => failure(
            "Connection timed out",
            "The server did not answer within 4 seconds.".to_string(),
            HINT_NETWORK,
        ),
        Some(ErrorKind::NetworkUnreachable) | Some(ErrorKind::HostUnreachable) => failure(
            "Network unreachable",
            format!("The network could not reach {host}."),
            "Check your network connection and that the address is right.",
        ),
        _ => failure(
            "Could not connect",
            format!("Could not connect to {host}:{port}."),
            HINT_NETWORK,
        ),
    }
}

fn run(
    args: SpawnArgs,
    cmd_rx: Receiver<WorkerCmd>,
    display: String,
    wake_rx: Option<WakeRx>,
    pending: Arc<AtomicBool>,
) {
    let emit = Emit {
        id: args.id,
        tx: &args.tx,
        wake: &*args.wake,
    };
    let stopped = || args.stop.load(Ordering::Relaxed);

    emit.send(WorkerEvent::Stage {
        stage: "Looking up address…",
    });
    let addrs: Vec<SocketAddr> = match (args.host.as_str(), args.port).to_socket_addrs() {
        Ok(iter) => iter.collect(),
        Err(_) => Vec::new(),
    };
    if addrs.is_empty() {
        emit.send(failure(
            "Could not find the server",
            format!("Could not find {}.", args.host),
            "Check the host name and that this computer is connected to the network.",
        ));
        return;
    }
    if stopped() {
        return;
    }

    emit.send(WorkerEvent::Stage {
        stage: "Connecting…",
    });
    let mut stream_opt: Option<TcpStream> = None;
    let mut last_err: Option<std::io::Error> = None;
    for addr in &addrs {
        if stopped() {
            return;
        }
        match TcpStream::connect_timeout(addr, Duration::from_secs(4)) {
            Ok(s) => {
                stream_opt = Some(s);
                break;
            }
            Err(e) => last_err = Some(e),
        }
    }
    let Some(mut stream) = stream_opt else {
        emit.send(connect_failure(&args.host, args.port, last_err.as_ref()));
        return;
    };
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(4)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(4)));

    // ---- Handshake ----
    emit.send(WorkerEvent::Stage {
        stage: "Negotiating security…",
    });
    let mut client = RfbClient::new();
    let mut password = args.password.clone();
    let mut buf = [0u8; 65536];
    let connected = loop {
        if stopped() {
            return;
        }
        match cmd_rx.try_recv() {
            Ok(WorkerCmd::Disconnect) | Err(TryRecvError::Disconnected) => return,
            // A vault lookup can deliver the password before the server challenges.
            Ok(WorkerCmd::Password(p)) => {
                if password.is_none() {
                    password = Some(p);
                }
            }
            Ok(_) => {}
            Err(TryRecvError::Empty) => {}
        }
        let out = client.take_out();
        if !out.is_empty() && stream.write_all(&out).is_err() {
            emit.send(failure(
                "Connection lost",
                format!("{display} closed the connection during the handshake."),
                HINT_NETWORK,
            ));
            return;
        }
        match stream.read(&mut buf) {
            Ok(0) => {
                emit.send(failure(
                    "Connection closed",
                    format!("{display} closed the connection during the VNC handshake."),
                    "Check that the address is a VNC server and that it accepts new connections.",
                ));
                return;
            }
            Ok(n) => client.feed(&buf[..n]),
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                emit.send(failure(
                    "Connection timed out",
                    format!("{display} did not finish the VNC handshake within 4 seconds."),
                    HINT_NETWORK,
                ));
                return;
            }
            Err(e) => {
                emit.send(failure(
                    "Connection lost",
                    format!("The connection to {display} failed during the handshake ({e})."),
                    HINT_NETWORK,
                ));
                return;
            }
        }
        let mut finished = None;
        for ev in client.drive() {
            match ev {
                RfbEvent::NeedAuth => {
                    emit.send(WorkerEvent::Stage {
                        stage: "Authenticating…",
                    });
                    let pw = match password.take() {
                        Some(p) => p,
                        None => {
                            emit.send(WorkerEvent::NeedPassword);
                            loop {
                                match cmd_rx.recv() {
                                    Ok(WorkerCmd::Password(p)) => break p,
                                    Ok(WorkerCmd::Disconnect) | Err(_) => return,
                                    Ok(_) => {}
                                }
                            }
                        }
                    };
                    client.authenticate(&pw);
                }
                RfbEvent::Connected {
                    width,
                    height,
                    name,
                } => {
                    finished = Some((width, height, name));
                }
                RfbEvent::Failed { message } => {
                    emit.send(classify_rfb_failure(message));
                    return;
                }
                _ => {}
            }
            if finished.is_some() {
                break;
            }
        }
        if let Some(c) = finished {
            break c;
        }
    };
    let (width, height, name) = connected;
    if stopped() {
        return;
    }
    {
        let mut guard = args.frame.lock().unwrap();
        let f = &mut *guard;
        f.fb = Framebuffer::new(width, height);
        f.pf = client.pf;
        f.generation = f.generation.wrapping_add(1);
        f.dirty.mark_full();
        publish_frame(f, &mut Vec::new());
    }
    emit.send(WorkerEvent::Ready {
        width,
        height,
        name,
    });
    (args.wake)();

    // ---- Normal operation ----
    // On Unix the socket is non-blocking and `poll(2)` waits on both it and a wake pipe, so an
    // input command is written immediately instead of waiting out a read timeout. Platforms
    // without the wake pipe fall back to a short read timeout.
    #[cfg(unix)]
    let _ = stream.set_nonblocking(true);
    #[cfg(not(unix))]
    let _ = stream.set_read_timeout(Some(Duration::from_millis(1)));
    let mut read_buf = vec![0u8; 262144];
    let mut tile_scratch = Vec::new();
    loop {
        if stopped() {
            return;
        }
        loop {
            match cmd_rx.try_recv() {
                Ok(WorkerCmd::Disconnect) | Err(TryRecvError::Disconnected) => return,
                Ok(WorkerCmd::Pointer { mask, x, y }) => client.pointer(mask, x, y),
                Ok(WorkerCmd::Key { keysym, down }) => client.key_event(keysym, down),
                Ok(WorkerCmd::Password(_)) => {}
                Err(TryRecvError::Empty) => break,
            }
        }
        if flush_dirty(&args, &mut tile_scratch, &pending) {
            (args.wake)();
        }
        let out = client.take_out();
        if !out.is_empty() && write_client_out(&mut stream, &out).is_err() {
            emit.send(closed(
                "Connection closed",
                format!("{display} closed the connection."),
                "The remote desktop may have logged out or restarted. Try again.",
            ));
            return;
        }

        #[cfg(unix)]
        {
            if let Some(rx) = wake_rx.as_ref() {
                drain_wake(rx);
                let pending = {
                    let guard = args.frame.lock().unwrap();
                    guard.generation != guard.published_gen
                };
                let timeout = if pending { 1 } else { 100 };
                let mut fds = [
                    libc::pollfd {
                        fd: stream.as_raw_fd(),
                        events: libc::POLLIN,
                        revents: 0,
                    },
                    libc::pollfd {
                        fd: rx.as_raw_fd(),
                        events: libc::POLLIN,
                        revents: 0,
                    },
                ];
                let n = unsafe { libc::poll(fds.as_mut_ptr(), 2, timeout) };
                if n < 0 {
                    let err = std::io::Error::last_os_error();
                    if err.kind() == std::io::ErrorKind::Interrupted {
                        continue;
                    }
                    emit.send(closed(
                        "Connection lost",
                        format!("The connection to {display} was interrupted ({err})."),
                        "The remote desktop may have restarted or the network dropped. Try again.",
                    ));
                    return;
                }
                if n == 0 {
                    continue;
                }
                if fds[1].revents != 0
                    && fds[0].revents & (libc::POLLIN | libc::POLLHUP | libc::POLLERR) == 0
                {
                    continue;
                }
                if fds[0].revents & (libc::POLLIN | libc::POLLHUP | libc::POLLERR) == 0 {
                    continue;
                }
            } else {
                // No wake pipe: poll the socket briefly so commands are still drained promptly.
                let mut pfd = libc::pollfd {
                    fd: stream.as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                };
                let n = unsafe { libc::poll(&mut pfd, 1, 2) };
                if n <= 0 {
                    continue;
                }
                if pfd.revents & (libc::POLLIN | libc::POLLHUP | libc::POLLERR) == 0 {
                    continue;
                }
            }
        }

        match stream.read(&mut read_buf) {
            Ok(0) => {
                emit.send(closed(
                    "Connection closed",
                    format!("{display} closed the connection."),
                    "The remote desktop may have logged out or restarted. Try again.",
                ));
                return;
            }
            Ok(n) => {
                client.feed(&read_buf[..n]);
                let (events, changed) = {
                    let mut guard = args.frame.lock().unwrap();
                    let f = &mut *guard;
                    let (events, changed) = client.drive_apply(&mut f.fb, &mut f.dirty);
                    if changed {
                        f.generation = f.generation.wrapping_add(1);
                        pending.store(true, Ordering::Release);
                    }
                    (events, changed)
                };
                for ev in &events {
                    if let RfbEvent::Failed { message } = ev {
                        emit.send(closed("Connection failed", message.clone(), HINT_NETWORK));
                        return;
                    }
                }
                // Pixel updates publish on the next loop turn (outside any UI frame); other
                // events (bell, clipboard, resize) need the UI poll.
                if !changed && !events.is_empty() {
                    (args.wake)();
                }
            }
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(e) => {
                emit.send(closed(
                    "Connection lost",
                    format!("The connection to {display} was interrupted ({e})."),
                    "The remote desktop may have restarted or the network dropped. Try again.",
                ));
                return;
            }
        }
    }
}

#[cfg(unix)]
fn drain_wake(rx: &UnixStream) {
    let mut buf = [0u8; 128];
    let mut s = rx;
    while matches!(s.read(&mut buf), Ok(n) if n > 0) {}
}

fn write_client_out(stream: &mut TcpStream, mut data: &[u8]) -> std::io::Result<()> {
    use std::io::ErrorKind;
    let deadline = std::time::Instant::now() + Duration::from_secs(4);
    while !data.is_empty() {
        match stream.write(data) {
            Ok(0) => return Err(std::io::Error::new(ErrorKind::WriteZero, "write zero")),
            Ok(n) => data = &data[n..],
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                if std::time::Instant::now() >= deadline {
                    return Err(std::io::Error::new(ErrorKind::TimedOut, "write timed out"));
                }
                #[cfg(unix)]
                {
                    let mut pfd = libc::pollfd {
                        fd: stream.as_raw_fd(),
                        events: libc::POLLOUT,
                        revents: 0,
                    };
                    unsafe { libc::poll(&mut pfd, 1, 50) };
                }
                #[cfg(not(unix))]
                {
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}
