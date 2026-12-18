//! V6: native graphical window — original zero-dependency X11 client.
//!
//! HostCode speaks the X11 protocol directly over the Unix socket:
//! no Electron, no toolkit, no third-party crates. The window draws
//! the V5 workbench frame (explorer / editor / terminal / status bar),
//! accepts keyboard editing into the active tab, Ctrl+S saves,
//! Ctrl+Q / Esc quits. Linux/X11 only; other platforms get a clear
//! error instead of a fake window. Wayland-only sessions need XWayland
//! (DISPLAY set), which is the common case on current desktops.

use crate::workbench::Workbench;
use std::io;

/// Parsed `$DISPLAY` value, e.g. `:0`, `:0.0`, `host:10.0`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Display {
    pub host: String,
    pub number: u32,
    pub screen: u32,
}

pub fn parse_display(s: &str) -> Option<Display> {
    let (host, rest) = s.rsplit_once(':')?;
    let (num, screen) = match rest.split_once('.') {
        Some((n, sc)) => (n, sc.parse().ok()?),
        None => (rest, 0),
    };
    Some(Display {
        host: host.to_string(),
        number: num.parse().ok()?,
        screen,
    })
}

/// One `~/.Xauthority` entry (only the fields we need).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthEntry {
    pub number: String,
    pub name: String,
    pub data: Vec<u8>,
}

/// Parse Xauthority bytes: big-endian u16 lengths, then
/// family/address/number/name/data per entry. Malformed tails stop
/// parsing instead of panicking — auth is best-effort.
pub fn parse_xauthority(bytes: &[u8]) -> Vec<AuthEntry> {
    fn take<'a>(b: &mut &'a [u8]) -> Option<&'a [u8]> {
        if b.len() < 2 {
            return None;
        }
        let len = u16::from_be_bytes([b[0], b[1]]) as usize;
        *b = &b[2..];
        if b.len() < len {
            return None;
        }
        let (head, tail) = b.split_at(len);
        *b = tail;
        Some(head)
    }
    let mut out = Vec::new();
    let mut rest = bytes;
    while rest.len() >= 2 {
        rest = &rest[2..]; // family
        let Some(_addr) = take(&mut rest) else { break };
        let Some(number) = take(&mut rest) else { break };
        let Some(name) = take(&mut rest) else { break };
        let Some(data) = take(&mut rest) else { break };
        out.push(AuthEntry {
            number: String::from_utf8_lossy(number).into_owned(),
            name: String::from_utf8_lossy(name).into_owned(),
            data: data.to_vec(),
        });
    }
    out
}

pub fn pick_cookie(entries: &[AuthEntry], display_number: u32) -> Option<Vec<u8>> {
    let want = display_number.to_string();
    entries
        .iter()
        .find(|e| e.name == "MIT-MAGIC-COOKIE-1" && e.number == want)
        .or_else(|| entries.iter().find(|e| e.name == "MIT-MAGIC-COOKIE-1"))
        .map(|e| e.data.clone())
}

/// What a keysym + modifier state means for the editor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyAction {
    Insert(char),
    Newline,
    Backspace,
    Delete,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    Save,
    Quit,
    Ignore,
}

pub fn key_action(keysym: u32, state: u16) -> KeyAction {
    const CONTROL: u16 = 1 << 2;
    if state & CONTROL != 0 {
        return match keysym {
            0x73 | 0x53 => KeyAction::Save, // s / S
            0x71 | 0x51 => KeyAction::Quit, // q / Q
            _ => KeyAction::Ignore,
        };
    }
    match keysym {
        0xff1b => KeyAction::Quit,       // Escape
        0xff0d | 0xff8d => KeyAction::Newline, // Return / KP_Enter
        0xff08 => KeyAction::Backspace,
        0xffff => KeyAction::Delete,
        0xff51 => KeyAction::Left,
        0xff53 => KeyAction::Right,
        0xff52 => KeyAction::Up,
        0xff54 => KeyAction::Down,
        0xff50 => KeyAction::Home,
        0xff57 => KeyAction::End,
        0xff09 => KeyAction::Insert('\t'),
        0x20..=0x7e => KeyAction::Insert(keysym as u8 as char),
        _ => KeyAction::Ignore,
    }
}

/// V26 mouse: what an X11 ButtonPress means for the editor.
/// Buttons 4/5 are the wheel; button 1 is a click at (x, y).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseAction {
    Click { x: i16, y: i16 },
    ScrollUp,
    ScrollDown,
    Ignore,
}

/// Decode an X11 ButtonPress packet (event code 4): detail=button,
/// event-x/event-y are signed 16-bit at offsets 24/26.
pub fn mouse_action(pkt: &[u8]) -> MouseAction {
    if pkt.len() < 32 || pkt[0] & 0x7f != 4 {
        return MouseAction::Ignore;
    }
    let x = i16::from_le_bytes([pkt[24], pkt[25]]);
    let y = i16::from_le_bytes([pkt[26], pkt[27]]);
    match pkt[1] {
        1 => MouseAction::Click { x, y },
        4 => MouseAction::ScrollUp,
        5 => MouseAction::ScrollDown,
        _ => MouseAction::Ignore,
    }
}

/// ImageText8 is Latin-1-ish; keep the frame ASCII-safe for the core font.
pub fn ascii_frame_line(s: &str) -> String {
    s.chars()
        .map(|c| if (' '..='~').contains(&c) { c } else { '?' })
        .collect()
}

fn pad4(n: usize) -> usize {
    (4 - (n % 4)) % 4
}

/// Encode one ImageText8 request (opcode 76), string capped at 255 bytes.
pub fn encode_image_text(drawable: u32, gc: u32, x: i16, y: i16, text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let n = bytes.len().min(255);
    let total = 16 + n + pad4(n);
    let mut out = Vec::with_capacity(total);
    out.push(76);
    out.push(n as u8);
    out.extend_from_slice(&((total / 4) as u16).to_le_bytes());
    out.extend_from_slice(&drawable.to_le_bytes());
    out.extend_from_slice(&gc.to_le_bytes());
    out.extend_from_slice(&x.to_le_bytes());
    out.extend_from_slice(&y.to_le_bytes());
    out.extend_from_slice(&bytes[..n]);
    out.resize(total, 0);
    out
}

#[cfg(target_os = "linux")]
mod x11 {
    use super::*;
    use std::io::{Read, Write};
    use std::os::unix::net::UnixStream;
    use std::path::PathBuf;
    use std::time::Duration;

    pub struct Conn {
        stream: UnixStream,
        rid_base: u32,
        rid_mask: u32,
        next_id: u32,
        pub root: u32,
        pub root_visual: u32,
        pub root_depth: u8,
        pub _white: u32,
        pub _black: u32,
        pub min_keycode: u8,
        pub max_keycode: u8,
    }

    fn rd_u16(b: &[u8], at: usize) -> u16 {
        u16::from_le_bytes([b[at], b[at + 1]])
    }
    fn rd_u32(b: &[u8], at: usize) -> u32 {
        u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
    }

    impl Conn {
        pub fn connect(display: &Display) -> io::Result<Conn> {
            let path = format!("/tmp/.X11-unix/X{}", display.number);
            let mut stream = UnixStream::connect(&path).map_err(|e| {
                io::Error::new(
                    e.kind(),
                    format!("cannot connect to X11 display :{} ({path}): {e}", display.number),
                )
            })?;
            // MIT-MAGIC-COOKIE-1 from ~/.Xauthority when present.
            let (auth_name, auth_data): (&[u8], Vec<u8>) = {
                let home = std::env::var("HOME").unwrap_or_default();
                let bytes = std::fs::read(PathBuf::from(home).join(".Xauthority"))
                    .unwrap_or_default();
                match pick_cookie(&parse_xauthority(&bytes), display.number) {
                    Some(cookie) => (b"MIT-MAGIC-COOKIE-1", cookie),
                    None => (b"", Vec::new()),
                }
            };
            let mut req = Vec::new();
            req.push(b'l'); // little-endian
            req.push(0);
            req.extend_from_slice(&11u16.to_le_bytes());
            req.extend_from_slice(&0u16.to_le_bytes());
            req.extend_from_slice(&(auth_name.len() as u16).to_le_bytes());
            req.extend_from_slice(&(auth_data.len() as u16).to_le_bytes());
            req.extend_from_slice(&[0, 0]);
            req.extend_from_slice(auth_name);
            req.resize(req.len() + pad4(auth_name.len()), 0);
            req.extend_from_slice(&auth_data);
            req.resize(req.len() + pad4(auth_data.len()), 0);
            stream.write_all(&req)?;

            let mut head = [0u8; 8];
            stream.read_exact(&mut head)?;
            if head[0] != 1 {
                let reason_len = head[1] as usize;
                let extra = rd_u16(&head, 6) as usize * 4;
                let mut rest = vec![0u8; extra];
                let _ = stream.read_exact(&mut rest);
                let reason = String::from_utf8_lossy(&rest[..reason_len.min(rest.len())]);
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    format!("X11 setup refused: {reason}"),
                ));
            }
            let extra = rd_u16(&head, 6) as usize * 4;
            let mut setup = vec![0u8; extra];
            stream.read_exact(&mut setup)?;
            // Setup body layout (little-endian).
            let rid_base = rd_u32(&setup, 4);
            let rid_mask = rd_u32(&setup, 8);
            let vendor_len = rd_u16(&setup, 16) as usize;
            let num_formats = setup[21] as usize;
            let min_keycode = setup[26];
            let max_keycode = setup[27];
            let screen_at = 32 + vendor_len + pad4(vendor_len) + num_formats * 8;
            if setup.len() < screen_at + 40 {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "short X11 setup"));
            }
            let s = &setup[screen_at..];
            Ok(Conn {
                stream,
                rid_base,
                rid_mask,
                next_id: 0,
                root: rd_u32(s, 0),
                _white: rd_u32(s, 8),
                _black: rd_u32(s, 12),
                root_visual: rd_u32(s, 32),
                root_depth: s[38],
                min_keycode,
                max_keycode,
            })
        }

        pub fn new_id(&mut self) -> u32 {
            self.next_id += 1;
            self.rid_base | (self.next_id & self.rid_mask)
        }

        pub fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
            self.stream.write_all(bytes)
        }

        pub fn flush(&mut self) -> io::Result<()> {
            self.stream.flush()
        }

        /// Read one 32-byte event/reply/error packet, plus any reply tail.
        pub fn read_packet(&mut self) -> io::Result<(Vec<u8>, Vec<u8>)> {
            let mut pkt = vec![0u8; 32];
            self.stream.read_exact(&mut pkt)?;
            let mut tail = Vec::new();
            if pkt[0] == 1 {
                let extra = rd_u32(&pkt, 4) as usize * 4;
                if extra > 0 {
                    tail = vec![0u8; extra];
                    self.stream.read_exact(&mut tail)?;
                }
            }
            Ok((pkt, tail))
        }

        pub fn set_timeout(&mut self, d: Option<Duration>) -> io::Result<()> {
            self.stream.set_read_timeout(d)
        }

        /// GetKeyboardMapping: keycode -> keysyms (first = unshifted).
        pub fn keyboard_mapping(&mut self) -> io::Result<Vec<Vec<u32>>> {
            let count = self.max_keycode - self.min_keycode + 1;
            let mut req = vec![101u8, count];
            req.extend_from_slice(&2u16.to_le_bytes());
            req.push(self.min_keycode);
            req.extend_from_slice(&[0, 0, 0]);
            self.send(&req)?;
            self.flush()?;
            loop {
                let (pkt, tail) = self.read_packet()?;
                if pkt[0] == 1 {
                    let per = pkt[1] as usize;
                    let mut map = Vec::new();
                    for i in 0..count as usize {
                        let mut syms = Vec::new();
                        for j in 0..per {
                            let at = (i * per + j) * 4;
                            if at + 4 <= tail.len() {
                                syms.push(rd_u32(&tail, at));
                            }
                        }
                        map.push(syms);
                    }
                    return Ok(map);
                }
                if pkt[0] == 0 {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "X11 error on GetKeyboardMapping",
                    ));
                }
            }
        }

        pub fn intern_atom(&mut self, name: &str) -> io::Result<u32> {
            let total = 8 + name.len() + pad4(name.len());
            let mut req = vec![16u8, 0];
            req.extend_from_slice(&((total / 4) as u16).to_le_bytes());
            req.extend_from_slice(&(name.len() as u16).to_le_bytes());
            req.extend_from_slice(&[0, 0]);
            req.extend_from_slice(name.as_bytes());
            req.resize(total, 0);
            self.send(&req)?;
            self.flush()?;
            loop {
                let (pkt, _) = self.read_packet()?;
                if pkt[0] == 1 {
                    return Ok(rd_u32(&pkt, 8));
                }
                if pkt[0] == 0 {
                    return Err(io::Error::new(io::ErrorKind::InvalidData, "X11 InternAtom error"));
                }
            }
        }
    }

    fn req_header(opcode: u8, byte1: u8, total: usize) -> Vec<u8> {
        let mut v = vec![opcode, byte1];
        v.extend_from_slice(&((total / 4) as u16).to_le_bytes());
        v
    }

    pub fn run_gui(wb: &mut Workbench, self_test: bool) -> io::Result<()> {
        let display_str = std::env::var("DISPLAY").unwrap_or_default();
        let display = parse_display(&display_str).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "DISPLAY is not set; HostCode GUI needs an X11 display (or XWayland)",
            )
        })?;
        let mut conn = Conn::connect(&display)?;
        let keymap = conn.keyboard_mapping().unwrap_or_default();
        let wm_protocols = conn.intern_atom("WM_PROTOCOLS").unwrap_or(0);
        let wm_delete = conn.intern_atom("WM_DELETE_WINDOW").unwrap_or(0);

        let win = conn.new_id();
        let font = conn.new_id();
        let gc = conn.new_id();
        let (mut width, mut height): (u16, u16) = (960, 640);

        // OpenFont "fixed"
        {
            let name = b"fixed";
            let total = 12 + name.len() + pad4(name.len());
            let mut r = req_header(45, 0, total);
            r.extend_from_slice(&font.to_le_bytes());
            r.extend_from_slice(&(name.len() as u16).to_le_bytes());
            r.extend_from_slice(&[0, 0]);
            r.extend_from_slice(name);
            r.resize(total, 0);
            conn.send(&r)?;
        }
        // CreateWindow: bg pixel + event mask (KeyPress|Exposure|StructureNotify)
        {
            let mask: u32 = (1 << 1) | (1 << 11);
            let total = 32 + 8;
            let mut r = req_header(1, conn.root_depth, total);
            r.extend_from_slice(&win.to_le_bytes());
            r.extend_from_slice(&conn.root.to_le_bytes());
            r.extend_from_slice(&0i16.to_le_bytes());
            r.extend_from_slice(&0i16.to_le_bytes());
            r.extend_from_slice(&width.to_le_bytes());
            r.extend_from_slice(&height.to_le_bytes());
            r.extend_from_slice(&0u16.to_le_bytes()); // border
            r.extend_from_slice(&1u16.to_le_bytes()); // InputOutput
            r.extend_from_slice(&conn.root_visual.to_le_bytes());
            r.extend_from_slice(&mask.to_le_bytes());
            r.extend_from_slice(&0x001e_1e2eu32.to_le_bytes()); // bg (TrueColor)
            // Event mask: KeyPress | ButtonPress (V26 mouse) |
            // Exposure | StructureNotify.
            r.extend_from_slice(&(1u32 | (1 << 2) | (1 << 15) | (1 << 17)).to_le_bytes());
            conn.send(&r)?;
        }
        // CreateGC: foreground, background, font
        {
            let mask: u32 = (1 << 2) | (1 << 3) | (1 << 14);
            let total = 16 + 12;
            let mut r = req_header(55, 0, total);
            r.extend_from_slice(&gc.to_le_bytes());
            r.extend_from_slice(&win.to_le_bytes());
            r.extend_from_slice(&mask.to_le_bytes());
            r.extend_from_slice(&0x00cd_d6f4u32.to_le_bytes()); // fg
            r.extend_from_slice(&0x001e_1e2eu32.to_le_bytes()); // bg
            r.extend_from_slice(&font.to_le_bytes());
            conn.send(&r)?;
        }
        // WM_NAME + WM_PROTOCOLS/WM_DELETE_WINDOW
        {
            let title = b"HostCode";
            let total = 24 + title.len() + pad4(title.len());
            let mut r = req_header(18, 0, total);
            r.extend_from_slice(&win.to_le_bytes());
            r.extend_from_slice(&39u32.to_le_bytes()); // WM_NAME
            r.extend_from_slice(&31u32.to_le_bytes()); // STRING
            r.push(8);
            r.extend_from_slice(&[0, 0, 0]);
            r.extend_from_slice(&(title.len() as u32).to_le_bytes());
            r.extend_from_slice(title);
            r.resize(total, 0);
            conn.send(&r)?;
            if wm_protocols != 0 && wm_delete != 0 {
                let total = 24 + 4;
                let mut r = req_header(18, 0, total);
                r.extend_from_slice(&win.to_le_bytes());
                r.extend_from_slice(&wm_protocols.to_le_bytes());
                r.extend_from_slice(&4u32.to_le_bytes()); // ATOM
                r.push(32);
                r.extend_from_slice(&[0, 0, 0]);
                r.extend_from_slice(&1u32.to_le_bytes());
                r.extend_from_slice(&wm_delete.to_le_bytes());
                conn.send(&r)?;
            }
        }
        // MapWindow
        {
            let mut r = req_header(8, 0, 8);
            r.extend_from_slice(&win.to_le_bytes());
            conn.send(&r)?;
            conn.flush()?;
        }

        let draw = |conn: &mut Conn, wb: &Workbench, width: u16, height: u16| -> io::Result<()> {
            // PolyFillRectangle: whole window background.
            let mut r = req_header(70, 0, 20);
            r.extend_from_slice(&win.to_le_bytes());
            r.extend_from_slice(&gc.to_le_bytes());
            r.extend_from_slice(&0i16.to_le_bytes());
            r.extend_from_slice(&0i16.to_le_bytes());
            r.extend_from_slice(&width.to_le_bytes());
            r.extend_from_slice(&height.to_le_bytes());
            conn.send(&r)?;
            let cols = ((width as usize) / 8).max(20);
            let rows = ((height as usize) / 16).max(6);
            let frame = wb.render_frame(cols, rows);
            for (i, line) in frame.lines().enumerate() {
                let text = ascii_frame_line(line.trim_end());
                if text.is_empty() {
                    continue;
                }
                let y = 14 + (i as i16) * 16;
                conn.send(&encode_image_text(win, gc, 6, y, &text))?;
            }
            conn.flush()
        };

        draw(&mut conn, wb, width, height)?;
        if self_test {
            // Prove the window lives: wait briefly for Expose, redraw, exit.
            conn.set_timeout(Some(Duration::from_millis(1500)))?;
            let mut saw_expose = false;
            for _ in 0..32 {
                match conn.read_packet() {
                    Ok((pkt, _)) => {
                        if pkt[0] & 0x7f == 12 {
                            saw_expose = true;
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
            draw(&mut conn, wb, width, height)?;
            // Sync: GetInputFocus reply flushes any async X errors from
            // the draw requests, so a silent bad request fails the test.
            conn.send(&[43, 0, 1, 0])?;
            conn.flush()?;
            let mut x_errors = 0;
            for _ in 0..64 {
                match conn.read_packet() {
                    Ok((pkt, _)) => {
                        if pkt[0] == 0 {
                            x_errors += 1;
                        } else if pkt[0] == 1 {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
            println!(
                "gui self-test: window mapped on :{}, expose={}, x-errors={}",
                display.number,
                if saw_expose { "yes" } else { "not-seen" },
                x_errors
            );
            if x_errors > 0 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("{x_errors} X11 error(s) during GUI draw"),
                ));
            }
            return Ok(());
        }

        loop {
            let (pkt, _) = conn.read_packet()?;
            match pkt[0] & 0x7f {
                12 => draw(&mut conn, wb, width, height)?, // Expose
                22 => {
                    // ConfigureNotify: new size at offsets 20/22.
                    width = rd_u16(&pkt, 20).max(200);
                    height = rd_u16(&pkt, 22).max(120);
                    draw(&mut conn, wb, width, height)?;
                }
                33 => {
                    // ClientMessage: WM_DELETE_WINDOW?
                    if rd_u32(&pkt, 12) == wm_delete && wm_delete != 0 {
                        return Ok(());
                    }
                }
                4 => {
                    // V26 ButtonPress: wheel scrolls the cursor,
                    // click moves it to the clicked row/column.
                    if let Some(t) = wb.session.active_tab_mut() {
                        match mouse_action(&pkt) {
                            MouseAction::ScrollUp => t.buffer.move_up(),
                            MouseAction::ScrollDown => t.buffer.move_down(),
                            MouseAction::Click { x, y } => {
                                if let Some(row) = crate::picker::row_at(y as i32, 14, 16) {
                                    let cur = t.buffer.cursor();
                                    for _ in cur.line..row {
                                        t.buffer.move_down();
                                    }
                                    for _ in row..cur.line {
                                        t.buffer.move_up();
                                    }
                                    t.buffer.move_home();
                                    for _ in 0..((x.max(6) - 6) / 8) {
                                        t.buffer.move_right();
                                    }
                                }
                            }
                            MouseAction::Ignore => {}
                        }
                    }
                    draw(&mut conn, wb, width, height)?;
                }
                2 => {
                    // KeyPress: detail=keycode, state at offset 28.
                    let keycode = pkt[1];
                    let state = rd_u16(&pkt, 28);
                    let idx = keycode.saturating_sub(conn.min_keycode) as usize;
                    let syms = keymap.get(idx).cloned().unwrap_or_default();
                    let shift = state & 1 != 0;
                    let keysym = if shift && syms.len() > 1 && syms[1] != 0 {
                        syms[1]
                    } else {
                        syms.first().copied().unwrap_or(0)
                    };
                    match key_action(keysym, state) {
                        KeyAction::Quit => return Ok(()),
                        KeyAction::Save => {
                            if let Some(t) = wb.session.active_tab_mut() {
                                if let Some(path) = t.path.clone() {
                                    std::fs::write(&path, t.buffer.text())?;
                                    t.buffer.mark_saved();
                                    wb.push_terminal(&format!("saved {}", path.display()));
                                }
                            }
                            draw(&mut conn, wb, width, height)?;
                        }
                        action => {
                            if let Some(t) = wb.session.active_tab_mut() {
                                match action {
                                    KeyAction::Insert(c) => t.buffer.insert_char(c),
                                    KeyAction::Newline => t.buffer.insert_char('\n'),
                                    KeyAction::Backspace => {
                                        t.buffer.backspace();
                                    }
                                    KeyAction::Delete => {
                                        t.buffer.delete_forward();
                                    }
                                    KeyAction::Left => t.buffer.move_left(),
                                    KeyAction::Right => t.buffer.move_right(),
                                    KeyAction::Up => t.buffer.move_up(),
                                    KeyAction::Down => t.buffer.move_down(),
                                    KeyAction::Home => t.buffer.move_home(),
                                    KeyAction::End => t.buffer.move_end(),
                                    _ => {}
                                }
                            }
                            draw(&mut conn, wb, width, height)?;
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

/// Which window backend this build actually has. Pure, so doctor/CLI
/// and tests agree; never claims a native window that is not built.
pub fn gui_backend_label() -> &'static str {
    if cfg!(target_os = "linux") {
        "gui: X11 window (Linux; Wayland needs XWayland/DISPLAY)"
    } else if cfg!(windows) {
        "gui: no native window yet (Windows: use `hostcode workbench`)"
    } else if cfg!(target_os = "macos") {
        "gui: no native window yet (macOS: use `hostcode workbench`)"
    } else {
        "gui: no native window yet (use `hostcode workbench`)"
    }
}

/// Open the graphical window. `self_test` maps + draws + exits (CI proof).
#[cfg(target_os = "linux")]
pub fn run_gui(wb: &mut Workbench, self_test: bool) -> io::Result<()> {
    x11::run_gui(wb, self_test)
}

#[cfg(not(target_os = "linux"))]
pub fn run_gui(_wb: &mut Workbench, _self_test: bool) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "HostCode GUI window is X11/Linux; on Windows/macOS use `hostcode workbench` (native window not built yet)",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gui_backend_label_honest_per_os() {
        let l = gui_backend_label();
        if cfg!(target_os = "linux") {
            assert!(l.contains("X11"));
        } else {
            assert!(l.contains("no native window yet"), "{l}");
        }
    }

    #[test]
    fn mouse_packet_decoding() {
        let mut pkt = vec![0u8; 32];
        pkt[0] = 4;
        pkt[1] = 1;
        pkt[24..26].copy_from_slice(&100i16.to_le_bytes());
        pkt[26..28].copy_from_slice(&46i16.to_le_bytes());
        assert_eq!(mouse_action(&pkt), MouseAction::Click { x: 100, y: 46 });
        pkt[1] = 4;
        assert_eq!(mouse_action(&pkt), MouseAction::ScrollUp);
        pkt[1] = 5;
        assert_eq!(mouse_action(&pkt), MouseAction::ScrollDown);
        pkt[0] = 2;
        assert_eq!(mouse_action(&pkt), MouseAction::Ignore);
        assert_eq!(mouse_action(&[4, 1]), MouseAction::Ignore);
    }

    #[test]
    fn display_parsing() {
        assert_eq!(
            parse_display(":0"),
            Some(Display { host: String::new(), number: 0, screen: 0 })
        );
        assert_eq!(parse_display(":10.1").unwrap().number, 10);
        assert_eq!(parse_display(":10.1").unwrap().screen, 1);
        assert_eq!(parse_display("myhost:2").unwrap().host, "myhost");
        assert_eq!(parse_display(""), None);
        assert_eq!(parse_display("nocolon"), None);
    }

    #[test]
    fn xauthority_roundtrip() {
        fn field(b: &mut Vec<u8>, data: &[u8]) {
            b.extend_from_slice(&(data.len() as u16).to_be_bytes());
            b.extend_from_slice(data);
        }
        let mut raw = Vec::new();
        raw.extend_from_slice(&256u16.to_be_bytes()); // family local
        field(&mut raw, b"myhost");
        field(&mut raw, b"0");
        field(&mut raw, b"MIT-MAGIC-COOKIE-1");
        field(&mut raw, &[7u8; 16]);
        raw.extend_from_slice(&[0xff, 0xff]); // malformed tail: no panic
        let entries = parse_xauthority(&raw);
        assert_eq!(entries.len(), 1);
        assert_eq!(pick_cookie(&entries, 0), Some(vec![7u8; 16]));
        assert_eq!(pick_cookie(&[], 0), None);
    }

    #[test]
    fn key_actions() {
        assert_eq!(key_action(0x61, 0), KeyAction::Insert('a'));
        assert_eq!(key_action(0xff0d, 0), KeyAction::Newline);
        assert_eq!(key_action(0xff08, 0), KeyAction::Backspace);
        assert_eq!(key_action(0xff1b, 0), KeyAction::Quit);
        assert_eq!(key_action(0x73, 1 << 2), KeyAction::Save);
        assert_eq!(key_action(0x71, 1 << 2), KeyAction::Quit);
        assert_eq!(key_action(0x61, 1 << 2), KeyAction::Ignore);
    }

    #[test]
    fn image_text_encoding_shape() {
        let r = encode_image_text(0x100, 0x101, 6, 14, "hello");
        assert_eq!(r[0], 76);
        assert_eq!(r[1], 5);
        assert_eq!(r.len() % 4, 0);
        assert_eq!(u16::from_le_bytes([r[2], r[3]]) as usize * 4, r.len());
        assert_eq!(&r[16..21], b"hello");
    }

    #[test]
    fn ascii_frame_sanitizes() {
        assert_eq!(ascii_frame_line("a|bé"), "a|b?");
    }
}
