//! RFB 3.3/3.7/3.8 protocol state machine (RFC 6143), transport-agnostic.
//!
//! Push received bytes with [`RfbClient::feed`], then call [`RfbClient::drive`] to make
//! progress; outgoing bytes accumulate in `out` and are collected with [`RfbClient::take_out`].
//! The client never allocates a socket: tests drive it entirely from synthetic server bytes,
//! and the session worker connects it to a TCP stream.

use crate::des;
use crate::framebuffer::{DirtyRects, Framebuffer, PixelFormat};

const SEC_NONE: u8 = 1;
const SEC_VNC_AUTH: u8 = 2;
const ENC_RAW: i32 = 0;
const ENC_COPY_RECT: i32 = 1;
const ENC_DESKTOP_SIZE: i32 = -223;
const ENC_LAST_RECT: i32 = -224;
const MAX_REASON: u64 = 65536;
const MAX_NAME: u64 = 1048576;
const MAX_CLIPBOARD: u64 = 4194304;
const MAX_RECT_BYTES: u64 = 268435456;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Version,
    SecCount,
    SecTypes,
    SecType33,
    Challenge,
    AwaitAuth,
    AuthResult,
    SecResultNone,
    FailureReasonLen,
    FailureReasonText,
    ServerInitFixed,
    ServerInitName,
    Normal,
    Dead,
}

/// Something the server told us, or something the client has to do next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The server sent its 16-byte VNC Authentication challenge. Call `authenticate`.
    NeedAuth,
    Connected {
        width: u16,
        height: u16,
        name: String,
    },
    RawRect {
        x: u16,
        y: u16,
        w: u16,
        h: u16,
        pixels: Vec<u8>,
    },
    CopyRect {
        x: u16,
        y: u16,
        w: u16,
        h: u16,
        sx: u16,
        sy: u16,
    },
    Resize {
        width: u16,
        height: u16,
    },
    Bell,
    Clipboard {
        text: String,
    },
    /// The handshake failed. The connection is finished; show `message`.
    Failed {
        message: String,
    },
}

/// The RFB client state machine.
pub struct RfbClient {
    rx: Vec<u8>,
    pos: usize,
    out: Vec<u8>,
    stage: Stage,
    /// Negotiated protocol minor version: 8, 7 or 3.
    pub minor: u8,
    pub width: u16,
    pub height: u16,
    pub pf: PixelFormat,
    pub name: String,
    challenge: [u8; 16],
    sec_n: usize,
    auth_failed: bool,
    in_update_left: u32,
    need_full_request: bool,
}

impl Default for RfbClient {
    fn default() -> Self {
        Self::new()
    }
}

impl RfbClient {
    pub fn new() -> RfbClient {
        RfbClient {
            rx: Vec::new(),
            pos: 0,
            out: Vec::new(),
            stage: Stage::Version,
            minor: 0,
            width: 0,
            height: 0,
            pf: PixelFormat::default(),
            name: String::new(),
            challenge: [0; 16],
            sec_n: 0,
            auth_failed: false,
            in_update_left: 0,
            need_full_request: false,
        }
    }

    pub fn feed(&mut self, bytes: &[u8]) {
        self.rx.extend_from_slice(bytes);
    }

    fn avail(&self) -> usize {
        self.rx.len() - self.pos
    }

    fn compact(&mut self) {
        if self.pos == self.rx.len() {
            self.rx.clear();
            self.pos = 0;
        } else if self.pos >= 1_048_576 || (self.pos > 65536 && self.pos * 2 >= self.rx.len()) {
            self.rx.drain(..self.pos);
            self.pos = 0;
        }
    }

    fn be16(&self, at: usize) -> u16 {
        u16::from_be_bytes([self.rx[at], self.rx[at + 1]])
    }

    fn be32(&self, at: usize) -> u32 {
        u32::from_be_bytes([
            self.rx[at],
            self.rx[at + 1],
            self.rx[at + 2],
            self.rx[at + 3],
        ])
    }

    fn bytes_to_text(b: &[u8]) -> String {
        String::from_utf8_lossy(b).into_owned()
    }

    fn fail_with(&mut self, message: impl Into<String>, events: &mut Vec<Event>) {
        self.stage = Stage::Dead;
        events.push(Event::Failed {
            message: message.into(),
        });
    }

    /// Collects the bytes queued by handshake steps.
    pub fn take_out(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.out)
    }

    /// True once the client has completed the handshake and can carry normal traffic.
    pub fn is_normal(&self) -> bool {
        self.stage == Stage::Normal
    }

    /// True while waiting for the application to call [`Self::authenticate`].
    pub fn awaiting_auth(&self) -> bool {
        self.stage == Stage::AwaitAuth
    }

    /// The handshake failed and the connection is finished.
    pub fn is_dead(&self) -> bool {
        self.stage == Stage::Dead
    }

    /// Requests a framebuffer update for a region. `incremental` false asks for every pixel;
    /// true lets the server send only what changed since the last request.
    pub fn request_update(&mut self, incremental: bool, x: u16, y: u16, w: u16, h: u16) {
        if self.stage != Stage::Normal {
            return;
        }
        self.out.push(3);
        self.out.push(if incremental { 1 } else { 0 });
        self.out.extend_from_slice(&x.to_be_bytes());
        self.out.extend_from_slice(&y.to_be_bytes());
        self.out.extend_from_slice(&w.to_be_bytes());
        self.out.extend_from_slice(&h.to_be_bytes());
    }

    /// Sends a PointerEvent (button mask bits: 1 left, 2 middle, 4 right, 8 wheel up, 16 wheel down).
    pub fn pointer(&mut self, mask: u8, x: u16, y: u16) {
        if self.stage != Stage::Normal {
            return;
        }
        self.out.push(5);
        self.out.push(mask);
        self.out.extend_from_slice(&x.to_be_bytes());
        self.out.extend_from_slice(&y.to_be_bytes());
    }

    /// Sends a KeyEvent for an X11 keysym.
    pub fn key_event(&mut self, keysym: u32, down: bool) {
        if self.stage != Stage::Normal {
            return;
        }
        self.out.push(4);
        self.out.push(if down { 1 } else { 0 });
        self.out.push(0);
        self.out.push(0);
        self.out.extend_from_slice(&keysym.to_be_bytes());
    }

    /// Answers the VNC Authentication challenge with `password` (may be empty).
    pub fn authenticate(&mut self, password: &str) {
        if self.stage != Stage::AwaitAuth {
            return;
        }
        let key = des::rfb_key(password);
        let first: [u8; 8] = self.challenge[..8].try_into().unwrap();
        let second: [u8; 8] = self.challenge[8..].try_into().unwrap();
        self.out
            .extend_from_slice(&des::encrypt_block(&key, &first));
        self.out
            .extend_from_slice(&des::encrypt_block(&key, &second));
        self.stage = Stage::AuthResult;
    }

    fn send_client_init(&mut self) {
        // shared = 1: keep other clients connected.
        self.out.push(1);
        // SetEncodings: type 2, one padding byte, a u16 encoding count.
        self.out.push(2);
        self.out.push(0);
        self.out.extend_from_slice(&3u16.to_be_bytes());
        self.out.extend_from_slice(&(ENC_RAW as u32).to_be_bytes());
        self.out
            .extend_from_slice(&(ENC_COPY_RECT as u32).to_be_bytes());
        self.out
            .extend_from_slice(&(ENC_DESKTOP_SIZE as u32).to_be_bytes());
        self.stage = Stage::ServerInitFixed;
    }

    fn begin_security(&mut self, kind: u8, events: &mut Vec<Event>) -> bool {
        if kind == SEC_NONE {
            if self.minor >= 8 {
                self.out.push(SEC_NONE);
                self.stage = Stage::SecResultNone;
            } else {
                if self.minor == 7 {
                    self.out.push(SEC_NONE);
                }
                self.send_client_init();
            }
            return true;
        }
        if kind == SEC_VNC_AUTH {
            if self.minor >= 7 {
                self.out.push(SEC_VNC_AUTH);
            }
            self.stage = Stage::Challenge;
            return true;
        }
        self.fail_with("The server selected an unsupported security type.", events);
        false
    }

    fn security_list_text(types: &[u8]) -> String {
        let mut names = Vec::new();
        for &t in types {
            let n = match t {
                1 => "None".to_string(),
                2 => "VNC Authentication".to_string(),
                5 => "RA2".to_string(),
                16 => "Tight".to_string(),
                18 => "SASL".to_string(),
                19 => "VeNCrypt".to_string(),
                30 => "Apple Diffie-Hellman".to_string(),
                other => format!("type {other}"),
            };
            names.push(n);
        }
        names.join(", ")
    }

    fn step(&mut self, events: &mut Vec<Event>) -> bool {
        match self.stage {
            Stage::Dead => false,
            Stage::Version => {
                if self.avail() < 12 {
                    return false;
                }
                let p = self.pos;
                // "RFB xxx.yyy\n"
                if &self.rx[p..p + 4] != b"RFB " || self.rx[p + 11] != b'\n' {
                    self.pos += 12;
                    self.fail_with(
                        "The server did not answer with an RFB protocol banner.",
                        events,
                    );
                    return true;
                }
                let major: u64 = (0..3)
                    .map(|i| (self.rx[p + 4 + i].wrapping_sub(b'0')) as u64)
                    .fold(0, |a, d| a * 10 + d);
                let minor: u64 = (0..3)
                    .map(|i| (self.rx[p + 8 + i].wrapping_sub(b'0')) as u64)
                    .fold(0, |a, d| a * 10 + d);
                self.pos += 12;
                if major != 3 || minor < 3 {
                    let msg =
                        format!("The server speaks an unsupported RFB version ({major}.{minor}).");
                    self.fail_with(msg, events);
                    return true;
                }
                let reply: &[u8] = if minor >= 8 {
                    self.minor = 8;
                    b"RFB 003.008\n"
                } else if minor >= 7 {
                    self.minor = 7;
                    b"RFB 003.007\n"
                } else {
                    self.minor = 3;
                    b"RFB 003.003\n"
                };
                self.out.extend_from_slice(reply);
                self.stage = if self.minor >= 7 {
                    Stage::SecCount
                } else {
                    Stage::SecType33
                };
                true
            }
            Stage::SecCount => {
                if self.avail() < 1 {
                    return false;
                }
                let n = self.rx[self.pos] as usize;
                self.pos += 1;
                if n == 0 {
                    self.stage = Stage::FailureReasonLen;
                    self.auth_failed = false;
                    return true;
                }
                self.sec_n = n;
                self.stage = Stage::SecTypes;
                true
            }
            Stage::SecTypes => {
                if self.avail() < self.sec_n {
                    return false;
                }
                let types = self.rx[self.pos..self.pos + self.sec_n].to_vec();
                self.pos += self.sec_n;
                let mut chosen: u8 = 0;
                if types.contains(&SEC_NONE) {
                    chosen = SEC_NONE;
                } else if types.contains(&SEC_VNC_AUTH) {
                    chosen = SEC_VNC_AUTH;
                }
                if chosen == 0 {
                    let msg = format!(
                        "The server only offers security types Framyne does not support (offered: {}).",
                        Self::security_list_text(&types)
                    );
                    self.fail_with(msg, events);
                    return true;
                }
                self.begin_security(chosen, events)
            }
            Stage::SecType33 => {
                if self.avail() < 4 {
                    return false;
                }
                let t = self.be32(self.pos);
                self.pos += 4;
                if t == 0 {
                    self.stage = Stage::FailureReasonLen;
                    self.auth_failed = false;
                    return true;
                }
                if t != 1 && t != 2 {
                    let msg = format!(
                        "The server requires security type {t}, which Framyne does not support."
                    );
                    self.fail_with(msg, events);
                    return true;
                }
                self.begin_security(t as u8, events)
            }
            Stage::Challenge => {
                if self.avail() < 16 {
                    return false;
                }
                self.challenge
                    .copy_from_slice(&self.rx[self.pos..self.pos + 16]);
                self.pos += 16;
                self.auth_failed = true;
                self.stage = Stage::AwaitAuth;
                events.push(Event::NeedAuth);
                true
            }
            Stage::AwaitAuth => false,
            Stage::AuthResult => {
                if self.avail() < 4 {
                    return false;
                }
                let r = self.be32(self.pos);
                self.pos += 4;
                if r == 0 {
                    self.send_client_init();
                    return true;
                }
                if self.minor >= 8 {
                    self.stage = Stage::FailureReasonLen;
                    return true;
                }
                self.fail_with(
                    "Authentication failed. Check the password and try again.",
                    events,
                );
                true
            }
            Stage::SecResultNone => {
                if self.avail() < 4 {
                    return false;
                }
                let r = self.be32(self.pos);
                self.pos += 4;
                if r == 0 {
                    self.send_client_init();
                    return true;
                }
                if self.minor >= 8 {
                    self.auth_failed = false;
                    self.stage = Stage::FailureReasonLen;
                    return true;
                }
                self.fail_with("The server rejected the connection.", events);
                true
            }
            Stage::FailureReasonLen => {
                if self.avail() < 4 {
                    return false;
                }
                let n = self.be32(self.pos) as u64;
                self.pos += 4;
                self.sec_n = n.min(MAX_REASON) as usize;
                self.stage = Stage::FailureReasonText;
                true
            }
            Stage::FailureReasonText => {
                if self.avail() < self.sec_n {
                    return false;
                }
                let text = Self::bytes_to_text(&self.rx[self.pos..self.pos + self.sec_n]);
                self.pos += self.sec_n;
                let reason = if text.is_empty() {
                    "no reason given".to_string()
                } else {
                    text
                };
                let message = if self.auth_failed {
                    "Authentication failed. Check the password and try again.".to_string()
                } else {
                    format!("The server refused the connection: {reason}")
                };
                self.fail_with(message, events);
                true
            }
            Stage::ServerInitFixed => {
                if self.avail() < 24 {
                    return false;
                }
                let p = self.pos;
                let w = self.be16(p);
                let h = self.be16(p + 2);
                let pf = PixelFormat::from_bytes(&self.rx[p + 4..p + 20]);
                let name_len_raw = self.be32(p + 20) as u64;
                self.pos += 24;
                self.width = w;
                self.height = h;
                self.pf = pf;
                self.sec_n = name_len_raw.min(MAX_NAME) as usize;
                if w == 0 || h == 0 {
                    self.fail_with("The server reported an empty desktop size.", events);
                    return true;
                }
                if !pf.supported() {
                    let msg = format!(
                        "The server uses a pixel format Framyne cannot decode ({} bpp, true colour: {}).",
                        pf.bpp, pf.true_colour
                    );
                    self.fail_with(msg, events);
                    return true;
                }
                self.stage = Stage::ServerInitName;
                true
            }
            Stage::ServerInitName => {
                if self.avail() < self.sec_n {
                    return false;
                }
                self.name = Self::bytes_to_text(&self.rx[self.pos..self.pos + self.sec_n]);
                self.pos += self.sec_n;
                self.stage = Stage::Normal;
                let (w, h) = (self.width, self.height);
                self.request_update(false, 0, 0, w, h);
                events.push(Event::Connected {
                    width: w,
                    height: h,
                    name: self.name.clone(),
                });
                true
            }
            Stage::Normal => self.normal_step(events),
        }
    }

    fn normal_step(&mut self, events: &mut Vec<Event>) -> bool {
        if self.in_update_left > 0 {
            return self.update_step(events);
        }
        if self.avail() < 1 {
            return false;
        }
        let t = self.rx[self.pos];
        if t == 0 {
            if self.avail() < 4 {
                return false;
            }
            let n = self.be16(self.pos + 2) as u32;
            self.pos += 4;
            self.in_update_left = n;
            self.update_step(events)
        } else if t == 1 {
            // SetColourMapEntries: type, pad, first(u16), count(u16), count * 6 bytes.
            if self.avail() < 6 {
                return false;
            }
            let n = self.be16(self.pos + 4) as usize;
            let total = 6 + n * 6;
            if self.avail() < total {
                return false;
            }
            self.pos += total;
            true
        } else if t == 2 {
            self.pos += 1;
            events.push(Event::Bell);
            true
        } else if t == 3 {
            if self.avail() < 8 {
                return false;
            }
            let n = self.be32(self.pos + 4) as u64;
            if n > MAX_CLIPBOARD {
                self.pos += 8;
                self.fail_with("The server sent an oversized clipboard payload.", events);
                return true;
            }
            let n = n as usize;
            if self.avail() < 8 + n {
                return false;
            }
            let text = Self::bytes_to_text(&self.rx[self.pos + 8..self.pos + 8 + n]);
            self.pos += 8 + n;
            events.push(Event::Clipboard { text });
            true
        } else {
            let msg = format!("The server sent an unrecognised message (type {t}).");
            self.fail_with(msg, events);
            true
        }
    }

    fn update_step(&mut self, events: &mut Vec<Event>) -> bool {
        let mut progressed = false;
        while self.in_update_left != 0 {
            if self.avail() < 12 {
                break;
            }
            let p = self.pos;
            let x = self.be16(p);
            let y = self.be16(p + 2);
            let w = self.be16(p + 4);
            let h = self.be16(p + 6);
            let enc = self.be32(p + 8) as i32;
            if enc == ENC_RAW {
                let total = w as u64 * h as u64 * self.pf.bytes_per_pixel();
                if total > MAX_RECT_BYTES {
                    self.fail_with(
                        "The server announced a framebuffer rectangle that is too large.",
                        events,
                    );
                    return true;
                }
                let total = total as usize;
                if self.avail() < 12 + total {
                    break;
                }
                let pixels = self.rx[p + 12..p + 12 + total].to_vec();
                self.pos += 12 + total;
                self.in_update_left -= 1;
                progressed = true;
                events.push(Event::RawRect { x, y, w, h, pixels });
            } else if enc == ENC_COPY_RECT {
                if self.avail() < 16 {
                    break;
                }
                let sx = self.be16(p + 12);
                let sy = self.be16(p + 14);
                self.pos += 16;
                self.in_update_left -= 1;
                progressed = true;
                events.push(Event::CopyRect { x, y, w, h, sx, sy });
            } else if enc == ENC_DESKTOP_SIZE {
                self.pos += 12;
                self.in_update_left -= 1;
                self.need_full_request = true;
                progressed = true;
                self.width = w;
                self.height = h;
                events.push(Event::Resize {
                    width: w,
                    height: h,
                });
            } else if enc == ENC_LAST_RECT {
                self.pos += 12;
                self.in_update_left = 0;
                progressed = true;
            } else {
                let msg = format!("The server used unsupported encoding {enc}.");
                self.fail_with(msg, events);
                return true;
            }
        }
        if self.in_update_left == 0 {
            if self.need_full_request {
                self.need_full_request = false;
                let (w, h) = (self.width, self.height);
                self.request_update(false, 0, 0, w, h);
            } else {
                let (w, h) = (self.width, self.height);
                self.request_update(true, 0, 0, w, h);
            }
            progressed = true;
        }
        progressed
    }

    /// Makes as much progress as the buffered bytes allow and returns the resulting events.
    pub fn drive(&mut self) -> Vec<Event> {
        let mut events = Vec::new();
        loop {
            let progressed = self.step(&mut events);
            self.compact();
            if !progressed {
                break;
            }
        }
        events
    }

    /// Like [`Self::drive`], but applies `RawRect`, `CopyRect` and `Resize` directly to `fb`
    /// while recording touched regions in `dirty`, avoiding the per-rectangle pixel copy that
    /// the public `Event` stream needs. Returns the non-pixel events and whether pixels changed.
    pub fn drive_apply(
        &mut self,
        fb: &mut Framebuffer,
        dirty: &mut DirtyRects,
    ) -> (Vec<Event>, bool) {
        let mut events = Vec::new();
        let mut changed = false;
        loop {
            let progressed = if self.stage == Stage::Normal {
                self.normal_step_apply(&mut events, fb, dirty, &mut changed)
            } else {
                self.step(&mut events)
            };
            self.compact();
            if !progressed {
                break;
            }
        }
        (events, changed)
    }

    fn normal_step_apply(
        &mut self,
        events: &mut Vec<Event>,
        fb: &mut Framebuffer,
        dirty: &mut DirtyRects,
        changed: &mut bool,
    ) -> bool {
        if self.in_update_left > 0 {
            return self.update_step_apply(events, fb, dirty, changed);
        }
        if self.avail() < 1 {
            return false;
        }
        let t = self.rx[self.pos];
        if t == 0 {
            if self.avail() < 4 {
                return false;
            }
            let n = self.be16(self.pos + 2) as u32;
            self.pos += 4;
            self.in_update_left = n;
            self.update_step_apply(events, fb, dirty, changed)
        } else if t == 1 {
            if self.avail() < 6 {
                return false;
            }
            let n = self.be16(self.pos + 4) as usize;
            let total = 6 + n * 6;
            if self.avail() < total {
                return false;
            }
            self.pos += total;
            true
        } else if t == 2 {
            self.pos += 1;
            events.push(Event::Bell);
            true
        } else if t == 3 {
            if self.avail() < 8 {
                return false;
            }
            let n = self.be32(self.pos + 4) as u64;
            if n > MAX_CLIPBOARD {
                self.pos += 8;
                self.fail_with("The server sent an oversized clipboard payload.", events);
                return true;
            }
            let n = n as usize;
            if self.avail() < 8 + n {
                return false;
            }
            let text = Self::bytes_to_text(&self.rx[self.pos + 8..self.pos + 8 + n]);
            self.pos += 8 + n;
            events.push(Event::Clipboard { text });
            true
        } else {
            let msg = format!("The server sent an unrecognised message (type {t}).");
            self.fail_with(msg, events);
            true
        }
    }

    fn update_step_apply(
        &mut self,
        events: &mut Vec<Event>,
        fb: &mut Framebuffer,
        dirty: &mut DirtyRects,
        changed: &mut bool,
    ) -> bool {
        let mut progressed = false;
        while self.in_update_left != 0 {
            if self.avail() < 12 {
                break;
            }
            let p = self.pos;
            let x = self.be16(p);
            let y = self.be16(p + 2);
            let w = self.be16(p + 4);
            let h = self.be16(p + 6);
            let enc = self.be32(p + 8) as i32;
            if enc == ENC_RAW {
                let total = w as u64 * h as u64 * self.pf.bytes_per_pixel();
                if total > MAX_RECT_BYTES {
                    self.fail_with(
                        "The server announced a framebuffer rectangle that is too large.",
                        events,
                    );
                    return true;
                }
                let total = total as usize;
                if self.avail() < 12 + total {
                    break;
                }
                let src = p + 12;
                if fb.apply_raw(&self.pf, x, y, w, h, &self.rx[src..src + total]) {
                    dirty.mark(x, y, w, h, fb.w, fb.h);
                    *changed = true;
                }
                self.pos += 12 + total;
                self.in_update_left -= 1;
                progressed = true;
            } else if enc == ENC_COPY_RECT {
                if self.avail() < 16 {
                    break;
                }
                let sx = self.be16(p + 12);
                let sy = self.be16(p + 14);
                self.pos += 16;
                self.in_update_left -= 1;
                if fb.apply_copy(x, y, w, h, sx, sy) {
                    dirty.mark(x, y, w, h, fb.w, fb.h);
                    *changed = true;
                }
                progressed = true;
            } else if enc == ENC_DESKTOP_SIZE {
                self.pos += 12;
                self.in_update_left -= 1;
                self.need_full_request = true;
                progressed = true;
                self.width = w;
                self.height = h;
                fb.resize(w, h);
                dirty.mark_full();
                *changed = true;
                events.push(Event::Resize {
                    width: w,
                    height: h,
                });
            } else if enc == ENC_LAST_RECT {
                self.pos += 12;
                self.in_update_left = 0;
                progressed = true;
            } else {
                let msg = format!("The server used unsupported encoding {enc}.");
                self.fail_with(msg, events);
                return true;
            }
        }
        if self.in_update_left == 0 {
            if self.need_full_request {
                self.need_full_request = false;
                let (w, h) = (self.width, self.height);
                self.request_update(false, 0, 0, w, h);
            } else {
                let (w, h) = (self.width, self.height);
                self.request_update(true, 0, 0, w, h);
            }
            progressed = true;
        }
        progressed
    }
}

/// Applies one `RawRect`, `CopyRect` or `Resize` event to a framebuffer. Returns true when the
/// framebuffer changed. Other events are ignored.
pub fn apply_event(fb: &mut Framebuffer, pf: &PixelFormat, ev: &Event) -> bool {
    match ev {
        Event::RawRect { x, y, w, h, pixels } => fb.apply_raw(pf, *x, *y, *w, *h, pixels),
        Event::CopyRect { x, y, w, h, sx, sy } => fb.apply_copy(*x, *y, *w, *h, *sx, *sy),
        Event::Resize { width, height } => {
            fb.resize(*width, *height);
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put_u16(v: &mut Vec<u8>, x: u16) {
        v.extend_from_slice(&x.to_be_bytes());
    }

    fn put_u32(v: &mut Vec<u8>, x: u32) {
        v.extend_from_slice(&x.to_be_bytes());
    }

    fn put_i32(v: &mut Vec<u8>, x: i32) {
        put_u32(v, x as u32);
    }

    fn pf_bgrx(v: &mut Vec<u8>) {
        v.push(32);
        v.push(24);
        v.push(0);
        v.push(1);
        put_u16(v, 255);
        put_u16(v, 255);
        put_u16(v, 255);
        v.extend_from_slice(&[16, 8, 0, 0, 0, 0]);
    }

    /// ServerInit bytes for a `w` by `h` BGRX desktop called `name`.
    fn server_init(w: u16, h: u16, name: &str) -> Vec<u8> {
        let mut v = Vec::new();
        put_u16(&mut v, w);
        put_u16(&mut v, h);
        pf_bgrx(&mut v);
        put_u32(&mut v, name.len() as u32);
        v.extend_from_slice(name.as_bytes());
        v
    }

    fn raw_rect_body(v: &mut Vec<u8>, x: u16, y: u16, w: u16, h: u16, pixels: &[u8]) {
        put_u16(v, x);
        put_u16(v, y);
        put_u16(v, w);
        put_u16(v, h);
        put_i32(v, 0);
        v.extend_from_slice(pixels);
    }

    fn update_header(v: &mut Vec<u8>, n: u16) {
        v.push(0);
        v.push(0);
        put_u16(v, n);
    }

    /// Drives a fresh client to the Normal stage with a 2x2 BGRX desktop, returning it.
    fn connected_38(name: &str) -> RfbClient {
        let mut c = RfbClient::new();
        c.feed(b"RFB 003.008\n");
        c.drive();
        c.take_out();
        c.feed(&[1, 1]);
        c.drive();
        c.take_out();
        let mut b = Vec::new();
        put_u32(&mut b, 0);
        c.feed(&b);
        c.drive();
        c.take_out();
        c.feed(&server_init(2, 2, name));
        let evs = c.drive();
        assert!(matches!(
            evs.as_slice(),
            [Event::Connected {
                width: 2,
                height: 2,
                ..
            }]
        ));
        c.take_out();
        c
    }

    #[test]
    fn rfb_38_passwordless_handshake_reaches_server_init_and_requests_the_first_frame() {
        let mut c = RfbClient::new();
        c.feed(b"RFB 003.008\n");
        assert!(c.drive().is_empty());
        let o = c.take_out();
        assert_eq!(o.len(), 12);
        assert_eq!((o[0], o[10]), (b'R', b'8'));

        c.feed(&[2, 2, 1]);
        c.drive();
        let o2 = c.take_out();
        assert_eq!(o2, vec![1]);

        // SecurityResult = 0, then ServerInit.
        let mut b = Vec::new();
        put_u32(&mut b, 0);
        c.feed(&b);
        c.drive();
        let o3 = c.take_out();
        // ClientInit (shared=1), SetEncodings with 3 encodings.
        assert_eq!(o3.len(), 17);
        assert_eq!(o3[0], 1);
        assert_eq!(&o3[1..5], &[2, 0, 0, 3]);
        assert_eq!(&o3[5..9], &[0, 0, 0, 0]);
        assert_eq!(&o3[9..13], &[0, 0, 0, 1]);
        assert_eq!(&o3[13..17], &[0xFF, 0xFF, 0xFF, 0x21]);

        c.feed(&server_init(2, 2, "Studio Mac"));
        let evs = c.drive();
        assert_eq!(evs.len(), 1);
        match &evs[0] {
            Event::Connected {
                width,
                height,
                name,
            } => {
                assert_eq!((*width, *height, name.as_str()), (2, 2, "Studio Mac"));
            }
            _ => panic!("expected Connected"),
        }
        let o4 = c.take_out();
        // FramebufferUpdateRequest incremental=0, x=0, y=0, w=2, h=2.
        assert_eq!(o4.len(), 10);
        assert_eq!((o4[0], o4[1], o4[8], o4[9]), (3, 0, 0, 2));
    }

    #[test]
    fn rfb_38_raw_rectangle_copyrect_desktop_resize_bell_and_clipboard() {
        let mut c = connected_38("D");

        let mut up = Vec::new();
        update_header(&mut up, 1);
        // 2x2 BGRX: red, green / blue, white.
        let px: [u8; 16] = [0, 0, 255, 0, 0, 255, 0, 0, 255, 0, 0, 0, 255, 255, 255, 0];
        raw_rect_body(&mut up, 0, 0, 2, 2, &px);
        c.feed(&up);
        let e1 = c.drive();
        assert_eq!(e1.len(), 1);
        let mut fb = Framebuffer::new(2, 2);
        match &e1[0] {
            Event::RawRect { x, y, w, h, pixels } => {
                assert_eq!((*x, *y, *w, *h), (0, 0, 2, 2));
                assert_eq!(pixels.len(), 16);
                assert!(fb.apply_raw(&c.pf, *x, *y, *w, *h, pixels));
            }
            _ => panic!("expected RawRect"),
        }
        let p = fb.rgba(0, 1);
        assert_eq!([p[0], p[1], p[2]], [0, 0, 255]);
        let red = fb.rgba(0, 0);
        assert_eq!([red[0], red[1], red[2]], [255, 0, 0]);
        let o = c.take_out();
        assert_eq!(o.len(), 10);
        assert_eq!(o[1], 1);

        // CopyRect (1,0) 1x1 from (0,0): copies red over green.
        let mut cp = Vec::new();
        update_header(&mut cp, 1);
        put_u16(&mut cp, 1);
        put_u16(&mut cp, 0);
        put_u16(&mut cp, 1);
        put_u16(&mut cp, 1);
        put_i32(&mut cp, 1);
        put_u16(&mut cp, 0);
        put_u16(&mut cp, 0);
        c.feed(&cp);
        let e2 = c.drive();
        assert_eq!(e2.len(), 1);
        match &e2[0] {
            Event::CopyRect { x, y, w, h, sx, sy } => {
                assert_eq!((*x, *sx, *sy, *w, *h), (1, 0, 0, 1, 1));
                assert!(fb.apply_copy(*x, *y, *w, *h, *sx, *sy));
            }
            _ => panic!("expected CopyRect"),
        }
        let copied = fb.rgba(1, 0);
        assert_eq!([copied[0], copied[1], copied[2]], [255, 0, 0]);
        c.take_out();

        // DesktopSize to 640x480.
        let mut rs = Vec::new();
        update_header(&mut rs, 1);
        put_u16(&mut rs, 0);
        put_u16(&mut rs, 0);
        put_u16(&mut rs, 640);
        put_u16(&mut rs, 480);
        put_i32(&mut rs, -223);
        c.feed(&rs);
        let e3 = c.drive();
        assert_eq!(e3.len(), 1);
        assert_eq!(
            e3[0],
            Event::Resize {
                width: 640,
                height: 480
            }
        );
        let o3 = c.take_out();
        // A full (non-incremental) request for the new size follows.
        assert_eq!(o3.len(), 10);
        assert_eq!(o3[1], 0);
        assert_eq!(&o3[6..10], &[0x02, 0x80, 0x01, 0xE0]);

        // Bell.
        c.feed(&[2]);
        assert_eq!(c.drive(), vec![Event::Bell]);

        // ServerCutText "hi".
        let mut ct = vec![3, 0, 0, 0];
        put_u32(&mut ct, 2);
        ct.extend_from_slice(b"hi");
        c.feed(&ct);
        let e5 = c.drive();
        assert_eq!(
            e5,
            vec![Event::Clipboard {
                text: "hi".to_string()
            }]
        );
    }

    #[test]
    fn rfb_38_vnc_authentication_encrypts_the_challenge_with_the_password() {
        let mut c = RfbClient::new();
        c.feed(b"RFB 003.008\n");
        c.drive();
        c.take_out();
        c.feed(&[1, 2]);
        c.drive();
        assert_eq!(c.take_out(), vec![2]);
        let challenge: [u8; 16] = [
            0x10, 0x20, 0x30, 0x40, 0x50, 0x60, 0x70, 0x80, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06,
            0x07, 0x08,
        ];
        c.feed(&challenge);
        let ev = c.drive();
        assert_eq!(ev, vec![Event::NeedAuth]);
        assert!(c.awaiting_auth());
        c.authenticate("secret");
        let out = c.take_out();
        assert_eq!(out.len(), 16);
        let key = des::rfb_key("secret");
        let want1 = des::encrypt_block(&key, &challenge[..8].try_into().unwrap());
        let want2 = des::encrypt_block(&key, &challenge[8..].try_into().unwrap());
        assert_eq!(&out[..8], &want1);
        assert_eq!(&out[8..], &want2);
    }

    #[test]
    fn rfb_38_vnc_authentication_succeeds_and_continues_to_server_init() {
        let mut c = RfbClient::new();
        c.feed(b"RFB 003.008\n");
        c.drive();
        c.take_out();
        c.feed(&[1, 2]);
        c.drive();
        c.take_out();
        c.feed(&[7u8; 16]);
        assert_eq!(c.drive(), vec![Event::NeedAuth]);
        c.authenticate("pw");
        c.take_out();
        // Server sends SecurityResult = 0 (OK).
        let mut b = Vec::new();
        put_u32(&mut b, 0);
        c.feed(&b);
        c.drive();
        let o = c.take_out();
        assert_eq!(o.len(), 17);
        assert_eq!(o[0], 1);
        // The extra SecurityResult must not be read after auth: feed ServerInit directly.
        c.feed(&server_init(4, 3, "Authed"));
        let ev = c.drive();
        assert_eq!(
            ev,
            vec![Event::Connected {
                width: 4,
                height: 3,
                name: "Authed".to_string()
            }]
        );
    }

    #[test]
    fn rfb_38_failed_authentication_reports_the_server_reason() {
        let mut c = RfbClient::new();
        c.feed(b"RFB 003.008\n");
        c.drive();
        c.take_out();
        c.feed(&[1, 2]);
        c.drive();
        c.take_out();
        c.feed(&[0u8; 16]);
        assert_eq!(c.drive(), vec![Event::NeedAuth]);
        c.authenticate("wrong");
        c.take_out();
        let mut b = Vec::new();
        put_u32(&mut b, 1);
        put_u32(&mut b, 8);
        b.extend_from_slice(b"too busy");
        c.feed(&b);
        let ev = c.drive();
        assert_eq!(
            ev,
            vec![Event::Failed {
                message: "Authentication failed. Check the password and try again.".to_string()
            }]
        );
        assert!(c.is_dead());
    }

    #[test]
    fn rfb_33_passwordless_server_skips_the_client_security_choice() {
        let mut c = RfbClient::new();
        c.feed(b"RFB 003.003\n");
        c.drive();
        let r = c.take_out();
        assert_eq!(r.len(), 12);
        assert_eq!(r[10], b'3');
        let mut t = Vec::new();
        put_u32(&mut t, 1);
        c.feed(&t);
        c.drive();
        let o = c.take_out();
        // ClientInit directly; no 1-byte security selection and no SecurityResult read.
        assert_eq!(o.len(), 17);
        assert_eq!(o[0], 1);
        c.feed(&server_init(800, 600, "Old"));
        let ev = c.drive();
        assert_eq!(
            ev,
            vec![Event::Connected {
                width: 800,
                height: 600,
                name: "Old".to_string()
            }]
        );
    }

    #[test]
    fn rfb_37_passwordless_server_goes_straight_to_server_init() {
        let mut c = RfbClient::new();
        c.feed(b"RFB 003.007\n");
        c.drive();
        c.take_out();
        c.feed(&[1, 1]);
        c.drive();
        let o = c.take_out();
        assert_eq!(o.len(), 18);
        assert_eq!((o[0], o[1], o[2]), (1, 1, 2));
        c.feed(&server_init(800, 600, "Mid"));
        let ev = c.drive();
        assert!(matches!(ev.as_slice(), [Event::Connected { .. }]));
    }

    #[test]
    fn rfb_reports_a_friendly_error_when_no_supported_security_type_is_offered() {
        let mut c = RfbClient::new();
        c.feed(b"RFB 003.008\n");
        c.drive();
        c.take_out();
        c.feed(&[2, 16, 19]);
        let ev = c.drive();
        match &ev[0] {
            Event::Failed { message } => {
                assert!(message.contains("Tight"));
                assert!(message.contains("VeNCrypt"));
            }
            _ => panic!("expected Failed"),
        }
    }

    #[test]
    fn rfb_reports_a_server_refusal_reason_when_zero_security_types_are_offered() {
        let mut c = RfbClient::new();
        c.feed(b"RFB 003.008\n");
        c.drive();
        c.take_out();
        let mut b = vec![0u8];
        put_u32(&mut b, 8);
        b.extend_from_slice(b"too busy");
        c.feed(&b);
        let ev = c.drive();
        assert_eq!(
            ev,
            vec![Event::Failed {
                message: "The server refused the connection: too busy".to_string()
            }]
        );
    }

    #[test]
    fn rfb_rejects_an_unsupported_pixel_format_with_a_clear_message() {
        let mut c = RfbClient::new();
        c.feed(b"RFB 003.008\n");
        c.drive();
        c.take_out();
        c.feed(&[1, 1]);
        c.drive();
        c.take_out();
        let mut b = Vec::new();
        put_u32(&mut b, 0);
        c.feed(&b);
        c.drive();
        c.take_out();
        // 8bpp colour-map format: not true colour.
        let mut bad = Vec::new();
        put_u16(&mut bad, 4);
        put_u16(&mut bad, 4);
        bad.extend_from_slice(&[8, 8, 0, 0]);
        bad.extend_from_slice(&[0u8; 12]);
        put_u32(&mut bad, 1);
        bad.push(b'A');
        c.feed(&bad);
        let ev = c.drive();
        match &ev[0] {
            Event::Failed { message } => assert!(message.contains("pixel format")),
            _ => panic!("expected Failed"),
        }
    }

    #[test]
    fn rfb_rejects_a_non_rfb_banner() {
        let mut c = RfbClient::new();
        c.feed(b"SSH-2.0-OpenSSH\n");
        let ev = c.drive();
        match &ev[0] {
            Event::Failed { message } => assert!(message.contains("RFB")),
            _ => panic!("expected Failed"),
        }
    }

    #[test]
    fn rfb_handles_a_raw_rectangle_split_across_many_feeds() {
        let mut c = connected_38("Split");
        let mut up = Vec::new();
        update_header(&mut up, 1);
        raw_rect_body(&mut up, 0, 0, 2, 2, &[9u8; 16]);
        for chunk in up.chunks(3) {
            c.feed(chunk);
            let ev = c.drive();
            assert!(ev.is_empty() || matches!(ev.as_slice(), [Event::RawRect { .. }]));
        }
        let _ = c.take_out();
        // Once the whole rectangle arrived, exactly one request goes out.
        let mut full = Vec::new();
        update_header(&mut full, 1);
        raw_rect_body(&mut full, 0, 0, 2, 2, &[1u8; 16]);
        c.feed(&full);
        let ev = c.drive();
        assert_eq!(ev.len(), 1);
        assert!(matches!(ev[0], Event::RawRect { .. }));
        assert_eq!(c.take_out().len(), 10);
    }
}
