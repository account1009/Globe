// SPDX-License-Identifier: GPL-3.0-or-later
//! Gets past networks that cut a connection when they read the name of a website in it.
//!
//! The first message of a TLS connection names the site in the clear. Some networks look for names there, and reset the
//! connection. TLS allows a message to be spread over several records, which servers put together again, but these
//! filters do not. The engine connects through this relay, a SOCKS server inside Globe. Connections go through as they
//! are, and only one that is cut before the server answers is made again, with its first message in two records. The
//! encryption is between the engine and the website as always, so certificates are checked as always too.
use std::{
    collections::{HashMap, HashSet}, ffi::{CStr, CString, c_char, c_int, c_long, c_void}, io::{self, ErrorKind, Read, Write},
    net::{IpAddr, Ipv4Addr, Ipv6Addr, Shutdown, SocketAddr, TcpListener, TcpStream}, sync::{Arc, Mutex, Once}, thread, time::{Duration, Instant},
};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
const IPV6_TIMEOUT: Duration = Duration::from_secs(3);
/// For how long addresses are kept, and IPv6 is left alone after it timed out.
const REMEMBER: Duration = Duration::from_secs(300);
/// Some networks drop what they block rather than reset the connection.
const FIRST_ANSWER: Duration = Duration::from_secs(6);
const LAST_ANSWER: Duration = Duration::from_secs(60);
const HANDSHAKE: u8 = 0x16;
const USER: &str = "globe";

struct Relay {
    /// Keeps other programs on this computer from using the relay.
    password: String,
    /// Servers that were only reached with a split message. They get one right away.
    blocked: Mutex<HashSet<SocketAddr>>,
    ipv6_failed: Mutex<Option<Instant>>,
    found: Mutex<HashMap<String, (Ipv4Addr, Instant)>>,
}

fn invalid(what: &str) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, what)
}

fn spawn(run: impl FnOnce() + Send + 'static) -> io::Result<()> {
    thread::Builder::new().name("relay".into()).stack_size(256 * 1024).spawn(run).map(drop)
}

/// Starts the relay, and returns its address as a proxy.
pub fn start() -> io::Result<String> {
    let mut random = [0; 16];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut random)?;
    let password: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    // With "socks5", the engine looks names up by itself, with the DNS server from the preferences.
    let address = format!("socks5://{USER}:{password}@{}", listener.local_addr()?);
    let relay = Arc::new(Relay { password, blocked: Default::default(), ipv6_failed: Default::default(), found: Default::default() });
    spawn(move || for client in listener.incoming() {
        match client {
            Ok(client) => {
                let relay = relay.clone();
                // An error only concerns this connection, which is closed by it.
                let _ = spawn(move || { let _ = relay.serve(client); });
            }
            // There may be too many open files, until some are closed.
            Err(_) => thread::sleep(Duration::from_millis(100)),
        }
    })?;
    Ok(address)
}

impl Relay {
    fn serve(&self, mut client: TcpStream) -> io::Result<()> {
        client.set_nodelay(true)?;
        client.set_read_timeout(Some(CONNECT_TIMEOUT))?;
        let address = self.negotiate(&mut client)?;
        let server = self.connect(address);
        // The engine may give an IPv6 address where only IPv4 works, and does not try another one through a proxy.
        if let Err(error) = &server && address.is_ipv4() {
            let code = match error.kind() {
                ErrorKind::ConnectionRefused => 5,
                ErrorKind::NetworkUnreachable => 3,
                _ => 4,
            };
            return client.write_all(&[5, code, 0, 1, 0, 0, 0, 0, 0, 0]);
        }
        client.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0])?;
        let message = first_message(&mut client, server.is_ok())?;
        client.set_read_timeout(None)?;
        let (server, address) = match server {
            Ok(server) => (server, address),
            Err(_) => {
                let name = name_in(&message).ok_or_else(|| invalid("no name"))?;
                let address = SocketAddr::new(self.look_up(&name)?.into(), address.port());
                (connect(address, CONNECT_TIMEOUT)?, address)
            }
        };
        let server = self.greet(&mut client, server, address, &message)?;
        server.set_read_timeout(None)?;

        let (mut from_client, mut to_server) = (client.try_clone()?, server.try_clone()?);
        spawn(move || {
            let _ = io::copy(&mut from_client, &mut to_server);
            let _ = to_server.shutdown(Shutdown::Write);
        })?;
        let _ = io::copy(&mut &server, &mut client);
        let _ = client.shutdown(Shutdown::Both);
        let _ = server.shutdown(Shutdown::Both);
        Ok(())
    }

    /// SOCKS 5 with a password (RFC 1928 and 1929). Returns where to connect to.
    fn negotiate(&self, client: &mut TcpStream) -> io::Result<SocketAddr> {
        fn take(client: &mut TcpStream, count: usize) -> io::Result<Vec<u8>> {
            let mut bytes = vec![0; count];
            client.read_exact(&mut bytes)?;
            Ok(bytes)
        }
        let start = take(client, 2)?;
        if start[0] != 5 {
            return Err(invalid("not SOCKS 5"));
        }
        if !take(client, start[1] as usize)?.contains(&2) {
            client.write_all(&[5, 0xff])?;
            return Err(invalid("no password"));
        }
        client.write_all(&[5, 2])?;
        let length = take(client, 2)?[1] as usize;
        let user = take(client, length)?;
        let length = take(client, 1)?[0] as usize;
        let password = take(client, length)?;
        if user != USER.as_bytes() || password != self.password.as_bytes() {
            client.write_all(&[1, 1])?;
            return Err(invalid("wrong password"));
        }
        client.write_all(&[1, 0])?;

        let request = take(client, 4)?;
        let ip: IpAddr = match (request[1], request[3]) {
            (1, 1) => <[u8; 4]>::try_from(take(client, 4)?).unwrap().into(),
            (1, 4) => Ipv6Addr::from(<[u8; 16]>::try_from(take(client, 16)?).unwrap()).into(),
            // A name would have to be looked up here, past the DNS server that the user chose.
            _ => {
                client.write_all(&[5, 8, 0, 1, 0, 0, 0, 0, 0, 0])?;
                return Err(invalid("unsupported request"));
            }
        };
        let port = take(client, 2)?;
        Ok(SocketAddr::new(ip, u16::from_be_bytes([port[0], port[1]])))
    }

    fn connect(&self, address: SocketAddr) -> io::Result<TcpStream> {
        if address.is_ipv4() {
            return connect(address, CONNECT_TIMEOUT);
        }
        if self.ipv6_failed.lock().unwrap().is_some_and(|time| time.elapsed() < REMEMBER) {
            return Err(ErrorKind::NetworkUnreachable.into());
        }
        connect(address, IPV6_TIMEOUT).inspect_err(|error| if error.kind() == ErrorKind::TimedOut {
            *self.ipv6_failed.lock().unwrap() = Some(Instant::now());
        })
    }

    fn look_up(&self, name: &str) -> io::Result<Ipv4Addr> {
        let found = self.found.lock().unwrap().get(name).filter(|(_, time)| time.elapsed() < REMEMBER).map(|(address, _)| *address);
        if let Some(address) = found {
            return Ok(address);
        }
        let address = look_up(name)?;
        self.found.lock().unwrap().insert(name.into(), (address, Instant::now()));
        Ok(address)
    }

    /// Passes on the first message, and waits for the first answer. Returns the connection that the server answered on.
    fn greet(&self, client: &mut TcpStream, mut server: TcpStream, address: SocketAddr, message: &[u8]) -> io::Result<TcpStream> {
        if message.first() != Some(&HANDSHAKE) {
            server.write_all(message)?;
            return Ok(server);
        }
        let known = self.blocked.lock().unwrap().contains(&address);
        if !known {
            if let Ok(answer) = exchange(&mut server, message, FIRST_ANSWER) {
                client.write_all(&answer)?;
                return Ok(server);
            }
            server = connect(address, CONNECT_TIMEOUT)?;
        }
        let answer = exchange(&mut server, &split(message), LAST_ANSWER)?;
        if !known {
            self.blocked.lock().unwrap().insert(address);
        }
        client.write_all(&answer)?;
        Ok(server)
    }
}

/// Reads a whole TLS record, or else what there is of another protocol if the server is not there to get it.
fn first_message(client: &mut TcpStream, connected: bool) -> io::Result<Vec<u8>> {
    let mut start = [0];
    if connected {
        // In some protocols the server speaks first, and in some nobody does for long.
        client.set_read_timeout(Some(Duration::from_millis(500)))?;
    }
    match client.peek(&mut start) {
        Ok(1) if start[0] == HANDSHAKE => {}
        Ok(1) if !connected => {
            let mut message = vec![0; 16 * 1024];
            let count = client.read(&mut message)?;
            message.truncate(count);
            return Ok(message);
        }
        _ if connected => return Ok(Vec::new()),
        _ => return Err(ErrorKind::UnexpectedEof.into()),
    }
    client.set_read_timeout(Some(CONNECT_TIMEOUT))?;
    let mut message = vec![0; 5];
    client.read_exact(&mut message)?;
    message.resize(5 + u16::from_be_bytes([message[3], message[4]]) as usize, 0);
    client.read_exact(&mut message[5..])?;
    Ok(message)
}

/// The name of the site in the first message of a TLS connection, or in an HTTP request.
fn name_in(message: &[u8]) -> Option<String> {
    let name = if message.first() == Some(&HANDSHAKE) {
        /// Takes a part that has its length in front, in this many bytes.
        fn part<'a>(rest: &mut &'a [u8], bytes: usize) -> Option<&'a [u8]> {
            let length = rest.get(..bytes)?.iter().fold(0, |length, byte| length << 8 | *byte as usize);
            let part = rest.get(bytes..bytes + length)?;
            *rest = &rest[bytes + length..];
            Some(part)
        }
        // The headers of the record and of the message, the version and the random bytes.
        let mut rest = message.get(5 + 4 + 2 + 32..)?;
        for bytes in [1, 2, 1] {
            part(&mut rest, bytes)?;
        }
        let mut extensions = part(&mut rest, 2)?;
        loop {
            let kind = extensions.get(..2)?;
            extensions = &extensions[2..];
            let mut content = part(&mut extensions, 2)?;
            if kind == [0, 0] {
                let mut names = part(&mut content, 2)?;
                names = names.strip_prefix(&[0])?;
                break part(&mut names, 2)?;
            }
        }
    } else {
        let line = message.split(|byte| *byte == b'\n').find(|line| line.get(..5).is_some_and(|start| start.eq_ignore_ascii_case(b"host:")))?;
        line[5..].trim_ascii().split(|byte| *byte == b':').next()?
    };
    let name = std::str::from_utf8(name).ok()?.to_ascii_lowercase();
    (!name.is_empty() && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"-._".contains(&byte))).then_some(name)
}

/// How to look names up, as in the engine's settings.
#[derive(Clone, Default, PartialEq)]
pub struct Dns {
    /// The server to ask over HTTPS, or none for the system's.
    pub server: Option<String>,
    /// Domains that are left to the system.
    pub exceptions: Vec<String>,
    /// The engine asks in a way that only it knows.
    pub unsupported: bool,
}
static DNS: Mutex<Dns> = Mutex::new(Dns { server: None, exceptions: Vec::new(), unsupported: true });

pub fn set_dns(dns: Dns) {
    *DNS.lock().unwrap() = dns;
}

/// Finds an IPv4 address with libcurl, which the engine brings along. It only says which one it has connected to.
fn look_up(name: &str) -> io::Result<Ipv4Addr> {
    let dns = DNS.lock().unwrap().clone();
    let within = |domain: &str| name.strip_suffix(domain).is_some_and(|rest| rest.is_empty() || rest.ends_with('.'));
    let server = dns.server.filter(|_| name.contains('.') && !within("local") && !dns.exceptions.iter().any(|domain| within(domain)));
    if dns.unsupported {
        return Err(ErrorKind::Unsupported.into());
    }
    static START: Once = Once::new();
    let text = |text: &str| CString::new(text).map_err(|_| invalid("a zero"));
    let (url, none) = (text(&format!("http://{name}:443/"))?, text("")?);
    let server = server.map(|server| text(&server)).transpose()?;
    // SAFETY: the options have the types that libcurl documents, and it copies the strings.
    unsafe {
        START.call_once(|| { curl_global_init(CURL_GLOBAL_DEFAULT); });
        let curl = curl_easy_init();
        if curl.is_null() {
            return Err(ErrorKind::OutOfMemory.into());
        }
        curl_easy_setopt(curl, CURLOPT_URL, url.as_ptr());
        curl_easy_setopt(curl, CURLOPT_PROXY, none.as_ptr());
        curl_easy_setopt(curl, CURLOPT_NOSIGNAL, 1 as c_long);
        curl_easy_setopt(curl, CURLOPT_CONNECT_ONLY, 1 as c_long);
        curl_easy_setopt(curl, CURLOPT_IPRESOLVE, CURL_IPRESOLVE_V4);
        curl_easy_setopt(curl, CURLOPT_CONNECTTIMEOUT, CONNECT_TIMEOUT.as_secs() as c_long);
        if let Some(server) = &server {
            curl_easy_setopt(curl, CURLOPT_DOH_URL, server.as_ptr());
        }
        let result = curl_easy_perform(curl);
        let mut address: *const c_char = std::ptr::null();
        curl_easy_getinfo(curl, CURLINFO_PRIMARY_IP, &mut address);
        let address = (!address.is_null()).then(|| CStr::from_ptr(address).to_string_lossy().parse().ok()).flatten();
        curl_easy_cleanup(curl);
        address.ok_or_else(|| io::Error::other(format!("libcurl error {result}")))
    }
}

const CURL_GLOBAL_DEFAULT: c_long = 3;
const CURL_IPRESOLVE_V4: c_long = 1;
const CURLOPT_URL: c_int = 10002;
const CURLOPT_PROXY: c_int = 10004;
const CURLOPT_CONNECTTIMEOUT: c_int = 78;
const CURLOPT_NOSIGNAL: c_int = 99;
const CURLOPT_IPRESOLVE: c_int = 113;
const CURLOPT_CONNECT_ONLY: c_int = 141;
const CURLOPT_DOH_URL: c_int = 10279;
const CURLINFO_PRIMARY_IP: c_int = 0x100000 + 32;
unsafe extern "C" {
    fn curl_global_init(flags: c_long) -> c_int;
    fn curl_easy_init() -> *mut c_void;
    fn curl_easy_setopt(curl: *mut c_void, option: c_int, ...) -> c_int;
    fn curl_easy_perform(curl: *mut c_void) -> c_int;
    fn curl_easy_getinfo(curl: *mut c_void, info: c_int, ...) -> c_int;
    fn curl_easy_cleanup(curl: *mut c_void);
}

fn connect(address: SocketAddr, timeout: Duration) -> io::Result<TcpStream> {
    let server = TcpStream::connect_timeout(&address, timeout)?;
    server.set_nodelay(true)?;
    Ok(server)
}

fn exchange(server: &mut TcpStream, message: &[u8], timeout: Duration) -> io::Result<Vec<u8>> {
    server.write_all(message)?;
    server.set_read_timeout(Some(timeout))?;
    let mut answer = vec![0; 16 * 1024];
    let count = server.read(&mut answer)?;
    if count == 0 {
        return Err(ErrorKind::UnexpectedEof.into());
    }
    answer.truncate(count);
    Ok(answer)
}

/// Spreads the message in a TLS record over two records, with only its first byte in the first one.
fn split(record: &[u8]) -> Vec<u8> {
    let (header, message) = record.split_at(5);
    if message.len() < 2 {
        return record.to_vec();
    }
    let mut records = Vec::with_capacity(record.len() + 5);
    for part in [&message[..1], &message[1..]] {
        records.extend_from_slice(&header[..3]);
        records.extend_from_slice(&(part.len() as u16).to_be_bytes());
        records.extend_from_slice(part);
    }
    records
}

#[cfg(test)]
mod tests {
    use super::*;

    const HELLO: &[u8] = b"\x16\x03\x01\x00\x0cname.example";

    /// A server behind a filter that cuts connections with a whole message, and answers the others with what it got.
    fn filtered(filter: bool) -> SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        thread::spawn(move || for client in listener.incoming() {
            let mut client = client.unwrap();
            let mut bytes = [0; 100];
            let count = client.read(&mut bytes).unwrap();
            if !(filter && bytes[..count] == *HELLO) {
                client.write_all(&bytes[..count]).unwrap();
                let _ = io::copy(&mut client.try_clone().unwrap(), &mut client);
            }
        });
        address
    }

    fn through(proxy: &str, password: &str, to: SocketAddr) -> io::Result<TcpStream> {
        let mut stream = TcpStream::connect(proxy.rsplit('@').next().unwrap())?;
        stream.write_all(&[5, 1, 2])?;
        stream.write_all(&[&[1, USER.len() as u8], USER.as_bytes(), &[password.len() as u8], password.as_bytes()].concat())?;
        let mut reply = [0; 4];
        stream.read_exact(&mut reply)?;
        assert_eq!(reply[..3], [5, 2, 1]);
        if reply[3] != 0 {
            return Err(ErrorKind::PermissionDenied.into());
        }
        stream.write_all(&[5, 1, 0, 1, 127, 0, 0, 1, (to.port() >> 8) as u8, to.port() as u8])?;
        let mut reply = [0; 10];
        stream.read_exact(&mut reply)?;
        if reply[1] == 0 { Ok(stream) } else { Err(ErrorKind::ConnectionRefused.into()) }
    }

    fn password(proxy: &str) -> &str {
        proxy.split([':', '@']).nth(2).unwrap()
    }

    fn talk(stream: &mut TcpStream, message: &[u8], expected: &[u8]) {
        stream.write_all(message).unwrap();
        let mut answer = vec![0; expected.len()];
        stream.read_exact(&mut answer).unwrap();
        assert_eq!(answer, expected);
    }

    #[test]
    fn splits_only_where_it_has_to() {
        let proxy = start().unwrap();
        let halves: &[u8] = b"\x16\x03\x01\x00\x01n\x16\x03\x01\x00\x0bame.example";
        assert_eq!(split(HELLO), halves);
        for (filter, expected) in [(false, HELLO), (true, halves)] {
            let server = filtered(filter);
            for _ in 0..2 {
                let mut stream = through(&proxy, password(&proxy), server).unwrap();
                talk(&mut stream, HELLO, expected);
                talk(&mut stream, b"and more", b"and more");
            }
        }
        // What is not TLS stays as it is.
        talk(&mut through(&proxy, password(&proxy), filtered(true)).unwrap(), b"GET / HTTP/1.1", b"GET / HTTP/1.1");
    }

    #[test]
    fn finds_names() {
        assert_eq!(name_in(b"GET / HTTP/1.1\r\nhost: Name.example:80\r\n\r\n").as_deref(), Some("name.example"));
        assert_eq!(name_in(b"GET / HTTP/1.1\r\n\r\n"), None);
        let part = |bytes: &[u8]| [&(bytes.len() as u16).to_be_bytes(), bytes].concat();
        let name = part(&[&[0][..], &part(b"name.example")].concat());
        let extensions = part(&[&[0, 23][..], &part(b""), &[0, 0], &part(&name)].concat());
        let hello = [&[HANDSHAKE, 3, 1, 0, 0, 1, 0, 0, 0, 3, 3][..], &[7; 32], &[1, 9], &part(&[19, 1]), &[1, 0], &extensions].concat();
        assert_eq!(name_in(&hello).as_deref(), Some("name.example"));
        // Any part of it is no reason to panic.
        for length in 0..hello.len() {
            assert_eq!(name_in(&hello[..length]), None);
        }
    }

    #[test]
    fn refuses() {
        let proxy = start().unwrap();
        assert!(through(&proxy, "wrong", filtered(false)).is_err());
        let closed = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        assert!(through(&proxy, password(&proxy), closed).is_err());
    }
}
