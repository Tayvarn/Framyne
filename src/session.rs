//! One VNC session's network worker.
//!
//! Each open session runs on its own background thread. The worker resolves and connects,
//! drives the transport-agnostic [`RfbClient`] handshake, applies framebuffer rectangles to a
//! shared [`FrameStore`], and forwards pointer/key input sent over its command channel. Events
//! for the interface travel back over `tx`; the waker asks the UI to poll.

use crate::framebuffer::{Framebuffer, PixelFormat};
use crate::rfb::{self, Event as RfbEvent, RfbClient};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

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
    /// Incremented whenever pixels change, so the UI knows when to re-upload the image.
    pub generation: u64,
}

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

/// Starts a session worker and returns the command channel for it.
pub fn spawn(args: SpawnArgs) -> Sender<WorkerCmd> {
    let (cmd_tx, cmd_rx) = channel();
    let display = format!("{}:{}", args.host, args.port);
    let _ = std::thread::Builder::new()
        .name("framyne-rfb".into())
        .spawn(move || run(args, cmd_rx, display));
    cmd_tx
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

fn run(args: SpawnArgs, cmd_rx: Receiver<WorkerCmd>, display: String) {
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
        let mut f = args.frame.lock().unwrap();
        f.fb = Framebuffer::new(width, height);
        f.pf = client.pf;
        f.generation = f.generation.wrapping_add(1);
    }
    emit.send(WorkerEvent::Ready {
        width,
        height,
        name,
    });
    (args.wake)();

    // ---- Normal operation ----
    let _ = stream.set_read_timeout(Some(Duration::from_millis(10)));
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
        let out = client.take_out();
        if !out.is_empty() && stream.write_all(&out).is_err() {
            emit.send(closed(
                "Connection closed",
                format!("{display} closed the connection."),
                "The remote desktop may have logged out or restarted. Try again.",
            ));
            return;
        }
        match stream.read(&mut buf) {
            Ok(0) => {
                emit.send(closed(
                    "Connection closed",
                    format!("{display} closed the connection."),
                    "The remote desktop may have logged out or restarted. Try again.",
                ));
                return;
            }
            Ok(n) => {
                client.feed(&buf[..n]);
                let events = client.drive();
                let mut changed = false;
                for ev in &events {
                    if let RfbEvent::Failed { message } = ev {
                        emit.send(closed("Connection failed", message.clone(), HINT_NETWORK));
                        return;
                    }
                    let mut f = args.frame.lock().unwrap();
                    if rfb::apply_event(&mut f.fb, &client.pf, ev) {
                        changed = true;
                    }
                }
                if changed {
                    let mut f = args.frame.lock().unwrap();
                    f.generation = f.generation.wrapping_add(1);
                    drop(f);
                    (args.wake)();
                } else if !events.is_empty() {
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
