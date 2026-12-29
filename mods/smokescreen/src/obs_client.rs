//! A small client for obs-websocket 5, part of OBS since version 28. Connects to 127.0.0.1 only.
use kit::json::Json;
use std::hash::{BuildHasher, Hasher};
use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

#[derive(Debug, PartialEq)]
pub enum Error { /// The password was refused.
    Auth, /// One request was refused.
    Refused(String), Other(String), Cancelled }
impl From<std::io::Error> for Error { fn from(e: std::io::Error) -> Error { Error::Other(e.to_string()) } }
impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result { match self { Error::Auth => f.write_str("password refused"), Error::Refused(s) | Error::Other(s) => f.write_str(s), Error::Cancelled => f.write_str("cancelled") } }
}
type Res<T> = Result<T, Error>;
fn bad<T>(s: &str) -> Res<T> { Err(Error::Other(s.into())) }

/// An object: `obj! { "name" => value, .. }`
#[macro_export]
macro_rules! obj { ($($k:literal => $v:expr),* $(,)?) => { kit::json::Json::Map(vec![$(($k.into(), $v.into())),*]) } }

pub fn base64(b: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    b.chunks(3).flat_map(|c| {
        let n = c.iter().fold(0u32, |n, &x| n << 8 | x as u32) << (8 * (3 - c.len()));
        (0..4).map(move |i| if i <= c.len() { ABC[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' })
    }).collect()
}
fn answer(password: &str, salt: &str, challenge: &str) -> String {
    let secret = base64(&kit::sha256(format!("{password}{salt}").as_bytes()));
    base64(&kit::sha256(format!("{secret}{challenge}").as_bytes()))
}
fn random() -> [u8; 8] { std::collections::hash_map::RandomState::new().build_hasher().finish().to_le_bytes() }

pub struct Client<'a> { socket: TcpStream, cancel: &'a AtomicBool, number: u32, until: Instant }
impl<'a> Client<'a> {
    pub fn connect(port: u16, password: &str, cancel: &'a AtomicBool) -> Res<Client<'a>> {
        let socket = TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_secs(4))?;
        socket.set_read_timeout(Some(Duration::from_millis(100)))?;
        socket.set_write_timeout(Some(Duration::from_secs(4)))?;
        socket.set_nodelay(true)?;
        let mut c = Client { socket, cancel, number: 0, until: Instant::now() + Duration::from_secs(4) };
        let key = base64(&[random(), random()].concat());
        write!(c.socket, "GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Protocol: obswebsocket.json\r\n\r\n")?;
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") { if head.len() > 16384 { return bad("no answer of a WebSocket server"); } head.push(c.bytes(1)?[0]); }
        if !head.starts_with(b"HTTP/1.1 101") { return bad("no WebSocket server"); }
        let hello = c.receive(0)?;
        let mut identify = obj! { "rpcVersion" => 1, "eventSubscriptions" => 0 };
        let a = &hello["authentication"];
        if !a.is_null() { identify.set("authentication", answer(password, a["salt"].str(), a["challenge"].str())); }
        c.send(1, identify)?;
        c.receive(2)?;
        Ok(c)
    }
    /// From here on nothing is interrupted: a scene changed halfway is worse than waiting five seconds.
    pub fn never_stop(&mut self) { static NEVER: AtomicBool = AtomicBool::new(false); self.cancel = &NEVER; }

    /// One request, one answer: the response data.
    pub fn ask(&mut self, kind: &str, data: Json) -> Res<Json> {
        self.until = Instant::now() + Duration::from_secs(5);
        self.number += 1;
        let id = self.number.to_string();
        self.send(6, obj! { "requestType" => kind, "requestId" => &*id, "requestData" => data })?;
        loop {
            let d = self.receive(7)?;
            if d["requestId"].str() != id { continue; }
            let s = &d["requestStatus"];
            return if s["result"].bool() { Ok(d["responseData"].clone()) } else { Err(Error::Refused(format!("{kind}: {} {}", s["code"].int(), s["comment"].str()))) };
        }
    }

    fn send(&mut self, op: i32, d: Json) -> Res<()> { self.frame(1, obj! { "op" => op, "d" => d }.write(false).as_bytes()) }
    fn receive(&mut self, op: i64) -> Res<Json> {
        loop {
            let j = Json::parse(&String::from_utf8_lossy(&self.message()?)).map_err(Error::Other)?;
            if !j["op"].is_null() && j["op"].int() == op { return Ok(j["d"].clone()); }
        }
    }
    fn bytes(&mut self, n: usize) -> Res<Vec<u8>> {
        let (mut b, mut have) = (vec![0; n], 0);
        while have < n {
            if self.cancel.load(Relaxed) { return Err(Error::Cancelled); }
            if Instant::now() > self.until { return bad("OBS did not answer in time."); }
            match self.socket.read(&mut b[have..]) {
                Ok(0) => return bad("OBS closed the connection"),
                Ok(k) => have += k,
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted) => {}
                Err(e) => return Err(e.into()),
            }
        }
        Ok(b)
    }
    /// What a client sends is masked.
    fn frame(&mut self, kind: u8, data: &[u8]) -> Res<()> {
        let mut f = vec![0x80 | kind];
        match data.len() { n @ 0..=125 => f.push(0x80 | n as u8), n @ 126..=65535 => { f.push(0xFE); f.extend((n as u16).to_be_bytes()); } n => { f.push(0xFF); f.extend((n as u64).to_be_bytes()); } }
        let mask = &random()[..4];
        f.extend(mask);
        f.extend(data.iter().zip(mask.iter().cycle()).map(|(d, m)| d ^ m));
        Ok(self.socket.write_all(&f)?)
    }
    fn message(&mut self) -> Res<Vec<u8>> {
        let mut all = Vec::new();
        loop {
            let h = self.bytes(2)?;
            let n = match h[1] & 127 { 126 => { let b = self.bytes(2)?; u16::from_be_bytes([b[0], b[1]]) as u64 } 127 => u64::from_be_bytes(self.bytes(8)?.try_into().unwrap()), n => n as u64 };
            if n > 64 << 20 { return bad("message too long"); }
            let data = self.bytes(n as usize)?;
            match h[0] & 15 {
                8 => {
                    let code = if data.len() >= 2 { u16::from_be_bytes([data[0], data[1]]) } else { 0 };
                    if code == 4009 { return Err(Error::Auth); }
                    return bad(&format!("OBS closed the connection ({code} {})", String::from_utf8_lossy(data.get(2..).unwrap_or_default())));
                }
                9 => { self.frame(10, &data)?; continue; }
                10 => continue,
                _ => all.extend(data),
            }
            if h[0] & 0x80 != 0 { return Ok(all); }
        }
    }
}
impl Drop for Client<'_> { fn drop(&mut self) { let _ = self.frame(8, &1000u16.to_be_bytes()); } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_password_goes_out_as_obs_wants_it() {
        for (b, t) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foobar", "Zm9vYmFy")] { assert_eq!(base64(b.as_bytes()), t); }
        // The example of the documentation of obs-websocket 5
        assert_eq!(answer("supersecretpassword", "lM1GncleQOaCu9lT1yeUZhFYnqhsLLP1G5lAGo3ixaI=", "+IxH4CnCiqpX1rM9scsNynZzbOe4KhDeYcTNS3PDaeY="), "1Ct943GAT+6YQUUX47Ia/ncufilbe6+oD6lY+5kaCu4=");
    }
}
