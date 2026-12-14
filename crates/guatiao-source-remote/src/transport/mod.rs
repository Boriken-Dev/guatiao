// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! What a link runs over: something that reads and writes whole frames.
//!
//! A byte stream (TCP, a Unix socket, a pipe, a child's stdio, a shared
//! memory ring, a QUIC stream) carries each frame behind its `u32` length,
//! as the link builds it; a message transport (a WebSocket) carries the
//! body alone, one frame per message. QUIC and WebTransport also carry
//! [`Datagrams`] beside the frames.

#![deny(unsafe_code)]

#[cfg(all(windows, any(feature = "local", feature = "tcp")))]
#[allow(unsafe_code)]
mod cancel;
pub mod child;
#[cfg(any(test, feature = "shm", all(feature = "rdma", target_os = "linux")))]
mod deferred;
#[cfg(feature = "local")]
pub mod local;
pub mod memory;
#[cfg(feature = "quic")]
pub mod quic;
#[cfg(feature = "rdma")]
pub mod rdma;
#[cfg(feature = "shm")]
#[allow(unsafe_code)]
pub mod shm;
pub mod stream;
#[cfg(feature = "tcp")]
pub mod tcp;
#[cfg(feature = "tls")]
pub mod tls;
#[cfg(any(feature = "ws", feature = "webtransport"))]
mod web;
#[cfg(feature = "webtransport")]
pub mod webtransport;
#[cfg(feature = "ws")]
pub mod ws;

use alloc::sync::Arc;
use core::time::Duration;
use std::io;

/// Reads whole frames.
pub trait FrameRead: Send {
    /// Reads the next frame's body into `buf` (replacing what it held).
    /// `Ok(false)` when the peer closed the link between frames; a body
    /// over `max` bytes is an error, read no further.
    fn read_frame(&mut self, buf: &mut Vec<u8>, max: usize) -> io::Result<bool>;

    /// As [`read_frame`](FrameRead::read_frame), asking `room(n)` for the
    /// buffer when a frame's `n` bytes do not fit `buf`'s capacity: a link
    /// hands out a large buffer it kept rather than have one allocated, so
    /// its reader holds none while it waits. A wrapper forwards it; a
    /// transport that does not know a frame's length first reads as
    /// `read_frame` does.
    fn read_frame_in(
        &mut self,
        buf: &mut Vec<u8>,
        max: usize,
        room: &mut dyn FnMut(usize) -> Vec<u8>,
    ) -> io::Result<bool> {
        let _ = room;
        self.read_frame(buf, max)
    }

    /// Bounds how long a read waits, or lifts the bound. A transport that
    /// cannot bound a read ignores it.
    fn set_timeout(&mut self, timeout: Option<Duration>) -> io::Result<()> {
        let _ = timeout;
        Ok(())
    }

    /// Tells the reader the largest frame the link will read from now on
    /// (its `max_frame`), before the peer can send one: a message transport
    /// whose channel judges a message by the bound in force when it
    /// arrives, ahead of the reader, needs it raised before that, not
    /// as the reader asks for the frame. The `max` of each read still
    /// bounds the frame it returns. A stream ignores it.
    fn set_max_frame(&mut self, bytes: usize) {
        let _ = bytes;
    }

    /// As [`set_max_frame`](FrameRead::set_max_frame), staged: the next
    /// `messages` frames not yet returned stay under the bound in force,
    /// every frame after them under `bytes`. Called before the peer can send
    /// either, so the frame that carries a proof is judged small and the
    /// calls pipelined behind it large. Answers whether the transport
    /// stages; a stream, which reads only what is asked, and a transport
    /// that cannot answer `false`, and the link raises the bound once the
    /// proof is through.
    fn set_max_frame_after(&mut self, messages: usize, bytes: usize) -> bool {
        let _ = (messages, bytes);
        false
    }

    /// Sets how many frames a message transport may read off the wire and
    /// hold ahead of the link's reader. A WebSocket or WebTransport channel
    /// starts at one, so a peer not yet admitted makes it hold one message
    /// at most; the link raises it once the peer is admitted. A transport
    /// with no read-ahead to set (a stream reads only what is asked)
    /// answers `Unsupported` and changes nothing. A reader that wraps another
    /// must forward the call (a failure other than `Unsupported` trips a
    /// debug assertion in the link).
    fn set_read_ahead(&mut self, frames: usize) -> io::Result<()> {
        let _ = frames;
        Err(io::ErrorKind::Unsupported.into())
    }

    /// The peer's identity as the transport proved it, `sha256:<hex>` (a
    /// TLS certificate's fingerprint), once the first read has run the
    /// transport's own handshake; `None` on a transport that proves none.
    fn peer_id(&self) -> Option<String> {
        None
    }

    /// Whether what crosses is encrypted by a TLS session the transport
    /// ran, which also proved this side's certificate to the peer (TLS,
    /// QUIC, WebSocket over TLS): what a server needs for server TLS. A
    /// wrapper forwards it, as `peer_id`.
    fn encrypted(&self) -> bool {
        false
    }

    /// Datagrams beside the link's frames, on a transport that has them
    /// (QUIC); `None` elsewhere. A wrapper forwards it.
    fn datagrams(&self) -> Option<Arc<dyn Datagrams>> {
        None
    }
}

/// Datagrams beside a link's frames: each delivered whole or not at all,
/// in any order, for what a caller accepts losing (a wire channel's
/// samples, a sensor's readings). A datagram is the bytes given and
/// nothing more, so a peer in any language reads it with its own stack.
pub trait Datagrams: Send + Sync {
    /// Sends one. Refused (`InvalidInput`) past [`max_size`](Datagrams::max_size),
    /// `Unsupported` when the peer takes none, `NotConnected` before the
    /// transport's handshake or after the link ended.
    fn send(&self, payload: &[u8]) -> io::Result<()>;

    /// The next one, waiting at most `timeout` (`None`: while the link
    /// lives); `Ok(None)` when the wait ran out. An error once the link
    /// ended.
    fn recv(&self, timeout: Option<Duration>) -> io::Result<Option<Vec<u8>>>;

    /// The largest payload the path takes now; `None` before the
    /// handshake, or when the peer takes none.
    fn max_size(&self) -> Option<usize>;
}

/// Writes whole frames.
pub trait FrameWrite: Send {
    /// Writes one frame, its 4-byte length first, as the link built it.
    fn write_frame(&mut self, frame: &[u8]) -> io::Result<()>;

    /// Says whether the frames about to be written carry a secret, until it
    /// is told otherwise. A writer that keeps a copy of a frame beyond the
    /// call (a queue) overwrites it when it is done with it if they do; the
    /// default ignores it.
    fn mark_secret(&mut self, secret: bool) {
        let _ = secret;
    }

    /// Writes one frame whose last bytes are `tail`, a large buffer kept
    /// out of `head`: `head` holds the length (counting `tail`) and the
    /// body up to it. A stream writes both without joining them.
    fn write_frame_parts(&mut self, head: &[u8], tail: &[u8]) -> io::Result<()> {
        let mut joined = Vec::with_capacity(head.len() + tail.len());
        joined.extend_from_slice(head);
        joined.extend_from_slice(tail);
        self.write_frame(&joined)
    }

    /// Writes frames one after another, as `write_frame` each. A stream
    /// writes them in one go.
    fn write_frames(&mut self, frames: &[&[u8]]) -> io::Result<()> {
        frames.iter().try_for_each(|f| self.write_frame(f))
    }

    /// Bounds how long a write waits while the peer takes nothing in, or
    /// lifts the bound: past it the write fails and the link ends. A
    /// transport that cannot bound a write ignores it.
    fn set_timeout(&mut self, timeout: Option<Duration>) -> io::Result<()> {
        let _ = timeout;
        Ok(())
    }

    /// Tells the writer the largest frame the peer takes (its `max_frame`),
    /// known once the handshake has agreed it. A message transport whose
    /// channel bounds a message by one number, both ways, raises it to the
    /// larger of this and what the reader allows; a stream ignores it.
    fn set_max_frame(&mut self, bytes: usize) {
        let _ = bytes;
    }

    /// Ends the link: the peer's reads end, and so do this side's.
    fn shutdown(&mut self) {}
}

/// Both halves of a connected transport, and what it reaches.
pub struct Connection {
    /// Where frames come from.
    pub reader: Box<dyn FrameRead>,
    /// Where frames go.
    pub writer: Box<dyn FrameWrite>,
    /// The peer, in words: an address, a path, a command.
    pub peer: String,
    /// Ends the connection both ways without the writer, which a blocked
    /// write may hold: a socket's `shutdown`.
    pub closer: Option<Box<dyn Fn() + Send + Sync>>,
}

impl core::fmt::Debug for Connection {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Connection")
            .field("peer", &self.peer)
            .finish()
    }
}

/// Makes connections: what a client reconnects through.
pub trait Connect: Send + Sync {
    /// A new connection to the peer.
    fn connect(&self) -> io::Result<Connection>;

    /// The peer, in words.
    fn describe(&self) -> String;
}
