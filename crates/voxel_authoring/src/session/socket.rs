//! A loopback TCP transport of newline-delimited text lines.

use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};

/// The bytes read from a connection at a time.
const CHUNK_SIZE: usize = 4096;

/// Describes a socket failure as text, by its operating system error number
/// when it has one.
fn describe(error: &io::Error) -> String {
    match error.raw_os_error() {
        Some(code) => format!("socket error {code}"),
        None => format!("socket error {error}"),
    }
}

/// A connected loopback TCP stream carrying newline-delimited text lines.
#[derive(Debug)]
pub struct Connection {
    /// The stream.
    stream: TcpStream,
    /// Bytes received after the last returned line.
    buffer: Vec<u8>,
}

impl Connection {
    /// Wraps a connected stream.
    fn new(stream: TcpStream) -> Self {
        Self {
            stream,
            buffer: Vec::new(),
        }
    }

    /// Connects to a listener on the loopback interface.
    pub fn connect(port: u16) -> Result<Self, String> {
        TcpStream::connect((Ipv4Addr::LOCALHOST, port))
            .map(Self::new)
            .map_err(|error| describe(&error))
    }

    /// Sends text followed by a newline, blocking until it is all written.
    pub fn send_line(&mut self, text: &str) -> Result<(), String> {
        let mut payload = Vec::with_capacity(text.len() + 1);
        payload.extend_from_slice(text.as_bytes());
        payload.push(b'\n');
        self.stream
            .write_all(&payload)
            .and_then(|()| self.stream.flush())
            .map_err(|error| describe(&error))
    }

    /// Takes the first buffered line, without its newline.
    fn take_line(&mut self) -> Option<String> {
        let newline = self.buffer.iter().position(|byte| *byte == b'\n')?;
        let rest = self.buffer.split_off(newline + 1);
        let mut line = std::mem::replace(&mut self.buffer, rest);
        line.pop();
        Some(String::from_utf8_lossy(&line).into_owned())
    }

    /// Reads one line, blocking until a newline arrives; surplus bytes stay
    /// buffered for the next call.
    pub fn read_line(&mut self) -> Result<String, String> {
        let mut chunk = [0_u8; CHUNK_SIZE];
        loop {
            if let Some(line) = self.take_line() {
                return Ok(line);
            }
            match self.stream.read(&mut chunk) {
                Ok(0) => return Err("the connection closed".to_owned()),
                Ok(count) => self.buffer.extend_from_slice(&chunk[..count]),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => return Err(describe(&error)),
            }
        }
    }
}

/// A non-blocking loopback TCP listener on an ephemeral port.
#[derive(Debug)]
pub struct Listener {
    /// The listening socket.
    socket: TcpListener,
    /// The bound port.
    port: u16,
}

impl Listener {
    /// Binds to an ephemeral loopback port and starts listening.
    pub fn listen() -> Result<Self, String> {
        let socket =
            TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|error| describe(&error))?;
        let port = socket
            .local_addr()
            .map_err(|error| describe(&error))?
            .port();
        socket
            .set_nonblocking(true)
            .map_err(|error| describe(&error))?;
        Ok(Self { socket, port })
    }

    /// The bound port.
    pub const fn port(&self) -> u16 {
        self.port
    }

    /// Accepts one pending connection without blocking; none when nothing is
    /// pending.
    pub fn accept(&self) -> Option<Connection> {
        let (stream, _) = self.socket.accept().ok()?;
        stream.set_nonblocking(false).ok()?;
        Some(Connection::new(stream))
    }
}
