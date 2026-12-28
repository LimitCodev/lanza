//! The Wayland protocol on its socket: requests written by hand, events read one by one, and the files both can carry.
//! See <https://wayland.freedesktop.org/docs/html/ch04.html>.

use crate::screen::Res;
use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    net::{
        RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, SendAncillaryBuffer, SendAncillaryMessage, SendFlags,
        recvmsg, sendmsg,
    },
};
use std::{
    collections::VecDeque,
    io::{self, IoSlice, IoSliceMut, Write as _},
    mem::MaybeUninit,
    os::{
        fd::{BorrowedFd, OwnedFd},
        unix::net::UnixStream,
    },
    time::Duration,
};

/// The object every connection starts with.
pub const DISPLAY: u32 = 1;

pub struct Event {
    pub obj: u32,
    pub op: u16,
    body: Vec<u8>,
}

impl Event {
    /// The word `i`; 0 past the end.
    pub fn u(&self, i: usize) -> u32 {
        self.body.as_chunks().0.get(i).map_or(0, |b| u32::from_ne_bytes(*b))
    }

    pub fn i(&self, i: usize) -> i32 {
        self.u(i).cast_signed()
    }

    /// A number with 8 bits of fraction.
    pub fn fixed(&self, i: usize) -> f32 {
        self.i(i) as f32 / 256.0
    }

    /// The text that starts at word `i`: its length with the final zero, and its bytes.
    pub fn text(&self, i: usize) -> String {
        let from = i * 4 + 4;
        let to = from + (self.u(i) as usize).saturating_sub(1);
        String::from_utf8_lossy(self.body.get(from..to).unwrap_or_default()).into_owned()
    }
}

/// The arguments of a request.
#[derive(Default)]
pub struct Args(Vec<u8>);

impl Args {
    #[must_use]
    pub fn u(mut self, v: u32) -> Self {
        self.0.extend(v.to_ne_bytes());
        self
    }

    #[must_use]
    pub fn text(self, s: &str) -> Self {
        let mut a = self.u(s.len() as u32 + 1);
        a.0.extend(s.as_bytes());
        // The final zero, and up to a whole word.
        a.0.resize((a.0.len() / 4 + 1) * 4, 0);
        a
    }
}

pub struct Wire {
    s: UnixStream,
    out: Vec<u8>,
    input: Vec<u8>,
    /// How much of `input` was read.
    at: usize,
    /// Events set aside while waiting for another one.
    aside: VecDeque<Event>,
    files: VecDeque<OwnedFd>,
    last: u32,
}

impl Wire {
    pub fn new(s: UnixStream) -> Wire {
        let (out, input, aside, files) = (Vec::new(), Vec::new(), VecDeque::new(), VecDeque::new());
        Wire { s, out, input, at: 0, aside, files, last: DISPLAY }
    }

    pub fn id(&mut self) -> u32 {
        self.last += 1;
        self.last
    }

    /// Puts a request in the queue that `flush` sends.
    pub fn args(&mut self, obj: u32, op: u16, a: &Args) {
        self.out.extend(obj.to_ne_bytes());
        self.out.extend(((8 + a.0.len() as u32) << 16 | u32::from(op)).to_ne_bytes());
        self.out.extend(&a.0);
    }

    pub fn req(&mut self, obj: u32, op: u16, words: &[u32]) {
        self.args(obj, op, &words.iter().fold(Args::default(), |a, w| a.u(*w)));
    }

    /// Asks for a word when all before it is done: the id of who will say it.
    pub fn sync(&mut self) -> u32 {
        let id = self.id();
        self.req(DISPLAY, 0, &[id]);
        id
    }

    pub fn flush(&mut self) -> Res<()> {
        self.send(None)
    }

    /// Sends the queue, and `file` with it.
    pub fn send(&mut self, file: Option<BorrowedFd<'_>>) -> Res<()> {
        let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
        let mut with = SendAncillaryBuffer::new(&mut space);
        if self.out.is_empty() {
            return Ok(());
        }
        let file = file.map(|f| [f]);
        if let Some(f) = &file {
            with.push(SendAncillaryMessage::ScmRights(f));
        }
        let sent =
            sendmsg(&self.s, &[IoSlice::new(&self.out)], &mut with, SendFlags::NOSIGNAL).map_err(io::Error::from);
        let sent = sent.and_then(|n| self.s.write_all(&self.out[n..]));
        self.out.clear();
        if sent.is_err() {
            // The compositor went: what it said last tells why, or that it closed the connection.
            while self.read(Some(Duration::ZERO))?.is_some() {}
        }
        Ok(sent?)
    }

    /// The file that came with the event just read.
    pub fn file(&mut self) -> Res<OwnedFd> {
        self.files.pop_front().ok_or_else(|| "Wayland: a file did not come".into())
    }

    /// The next event; `None` when there is none for the time `wait`.
    pub fn next(&mut self, wait: Option<Duration>) -> Res<Option<Event>> {
        if let Some(e) = self.aside.pop_front() {
            return Ok(Some(e));
        }
        self.read(wait)
    }

    /// Waits for an event of one of `objs`, and sets aside those before it.
    pub fn until(&mut self, objs: &[u32]) -> Res<Event> {
        let before = self.aside.iter().position(|e| objs.contains(&e.obj));
        if let Some(e) = before.and_then(|i| self.aside.remove(i)) {
            return Ok(e);
        }
        loop {
            if let Some(e) = self.read(None)? {
                if objs.contains(&e.obj) {
                    return Ok(e);
                }
                self.aside.push_back(e);
            }
        }
    }

    fn read(&mut self, wait: Option<Duration>) -> Res<Option<Event>> {
        loop {
            if let Some(e) = self.whole()? {
                return Ok(Some(e));
            }
            if let Some(d) = wait {
                let t = Timespec { tv_sec: d.as_secs().cast_signed(), tv_nsec: d.subsec_nanos().into() };
                match poll(&mut [PollFd::new(&self.s, PollFlags::IN)], Some(&t)) {
                    Ok(0) => return Ok(None),
                    Ok(_) | Err(rustix::io::Errno::INTR) => {}
                    Err(e) => return Err(e.into()),
                }
            }
            self.more()?;
        }
    }

    /// The first event in `input`, if all of it is there.
    fn whole(&mut self) -> Res<Option<Event>> {
        let Some((head, rest)) = self.input[self.at..].split_first_chunk::<8>() else { return Ok(None) };
        let [obj, word] = [0, 4].map(|i| u32::from_ne_bytes([head[i], head[i + 1], head[i + 2], head[i + 3]]));
        let n = (word >> 16) as usize;
        let len = n.checked_sub(8).ok_or("Wayland: an event shorter than its head")?;
        let Some(body) = rest.get(..len) else { return Ok(None) };
        let e = Event { obj, op: word as u16, body: body.to_vec() };
        self.at += n;
        // The compositor ends the connection after it.
        if (e.obj, e.op) == (DISPLAY, 0) {
            return Err(format!("Wayland: {} (object {}, code {})", e.text(2), e.u(0), e.u(1)).into());
        }
        Ok(Some(e))
    }

    fn more(&mut self) -> Res<()> {
        self.input.drain(..self.at);
        self.at = 0;
        let mut buf = [0; 4096];
        // As many files as a message can have, which is 28 in libwayland: any left out would be lost.
        let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(28))];
        let mut with = RecvAncillaryBuffer::new(&mut space);
        let n = match recvmsg(&self.s, &mut [IoSliceMut::new(&mut buf)], &mut with, RecvFlags::CMSG_CLOEXEC) {
            Err(rustix::io::Errno::INTR) => return Ok(()),
            r => r?.bytes,
        };
        if n == 0 {
            return Err("Wayland: the compositor closed the connection".into());
        }
        self.input.extend(&buf[..n]);
        for m in with.drain() {
            if let RecvAncillaryMessage::ScmRights(f) = m {
                self.files.extend(f);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read as _;

    #[test]
    fn requests_and_events_have_the_same_form() {
        let (a, mut b) = UnixStream::pair().unwrap();
        let mut w = Wire::new(a);
        w.args(3, 7, &Args::default().u(5).text("abc").text("abcd"));
        w.flush().unwrap();
        let mut got = [0; 32];
        b.read_exact(&mut got).unwrap();
        // The length counts the final zero, and the text is filled up to whole words.
        assert_eq!(got[4..8], (32u32 << 16 | 7).to_ne_bytes());
        assert_eq!(&got[12..], b"\x04\0\0\0abc\0\x05\0\0\0abcd\0\0\0\0");
        // The same back, in two pieces.
        b.write_all(&got[..10]).unwrap();
        assert!(w.next(Some(Duration::ZERO)).unwrap().is_none());
        b.write_all(&got[10..]).unwrap();
        let e = w.next(None).unwrap().unwrap();
        assert_eq!((e.obj, e.op, e.u(0), e.text(1).as_str(), e.text(3).as_str()), (3, 7, 5, "abc", "abcd"));
        assert_eq!((e.u(99), e.text(99).as_str(), e.text(0).as_str()), (0, "", "\u{4}\0\0\0"), "past the end");
    }

    #[test]
    fn why_the_compositor_went_is_told_when_nothing_more_can_be_sent() {
        let (a, mut b) = UnixStream::pair().unwrap();
        let mut w = Wire::new(a);
        let head: Vec<u8> = [1u32, 24 << 16, 9, 2, 3].iter().flat_map(|v| v.to_ne_bytes()).collect();
        b.write_all(&[&head[..], b"no\0\0"].concat()).unwrap();
        drop(b);
        w.sync();
        assert_eq!(w.flush().err().unwrap().to_string(), "Wayland: no (object 9, code 2)");
        w.sync();
        assert_eq!(w.flush().err().unwrap().to_string(), "Wayland: the compositor closed the connection");
    }

    #[test]
    fn a_compositor_that_goes_or_errs_is_told() {
        let (a, mut b) = UnixStream::pair().unwrap();
        let mut w = Wire::new(a);
        let mut e = Vec::new();
        for v in [1u32, 28 << 16, 9, 2, 3] {
            e.extend(v.to_ne_bytes());
        }
        b.write_all(&e).unwrap();
        b.write_all(b"no\0\0\0\0\0\0").unwrap();
        assert_eq!(w.next(None).err().unwrap().to_string(), "Wayland: no (object 9, code 2)");
        b.write_all(&[2, 0, 0, 0, 0, 0, 3, 0]).unwrap();
        w.at = w.input.len();
        assert!(w.next(None).is_err(), "an event of 3 bytes");
        w.at = w.input.len();
        drop(b);
        assert!(w.next(None).is_err());
    }
}
