//! The native messaging framing of Chromium and Firefox.
//!
//! Both browser families use the same wire format: a 32 bit length prefix in
//! native byte order, followed by that many bytes of UTF-8 JSON. The same
//! framing is used between the app and the native host, so only one
//! implementation has to exist.

use std::io::{self, Read, Write};

/// The largest frame that is read from a peer.
///
/// Chromium allows a megabyte per message from the host. The limit is a
/// little higher so a large answer is never cut in half, but it stays small
/// enough that a broken peer cannot make the process allocate without
/// bound.
pub const MAX_FRAME_BYTES: usize = 8 * 1024 * 1024;

/// Wraps a payload into a length prefixed frame.
pub fn encode_frame(payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 4);
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(payload);
    out
}

/// Writes one frame and flushes it.
pub fn write_frame<W: Write>(writer: &mut W, payload: &[u8]) -> io::Result<()> {
    writer.write_all(&encode_frame(payload))?;
    writer.flush()
}

/// Reads one frame.
///
/// Returns `Ok(None)` when the peer closed the connection between two
/// frames, which is the normal way a native messaging session ends.
pub fn read_frame<R: Read>(reader: &mut R) -> io::Result<Option<Vec<u8>>> {
    let mut length = [0u8; 4];
    if !read_header(reader, &mut length)? {
        return Ok(None);
    }
    let size = u32::from_le_bytes(length) as usize;
    if size > MAX_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "native messaging frame is too large",
        ));
    }
    let mut payload = vec![0u8; size];
    reader.read_exact(&mut payload)?;
    Ok(Some(payload))
}

/// Reads the four length bytes, reporting a clean end of stream.
fn read_header<R: Read>(reader: &mut R, out: &mut [u8; 4]) -> io::Result<bool> {
    let mut filled = 0;
    while filled < out.len() {
        match reader.read(&mut out[filled..])? {
            0 => {
                if filled == 0 {
                    return Ok(false);
                }
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "native messaging frame ended in the middle",
                ));
            }
            read => filled += read,
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_round_trip() {
        let payload = b"{\"type\":\"hello\"}".to_vec();
        let mut buffer = Vec::new();
        write_frame(&mut buffer, &payload).expect("write");
        let mut reader = buffer.as_slice();
        let read = read_frame(&mut reader).expect("read").expect("some");
        assert_eq!(read, payload);
    }

    #[test]
    fn several_frames_are_read_in_order() {
        let mut buffer = Vec::new();
        write_frame(&mut buffer, b"one").expect("write");
        write_frame(&mut buffer, b"two").expect("write");
        let mut reader = buffer.as_slice();
        assert_eq!(
            read_frame(&mut reader).expect("read").expect("some"),
            b"one".to_vec()
        );
        assert_eq!(
            read_frame(&mut reader).expect("read").expect("some"),
            b"two".to_vec()
        );
        assert!(read_frame(&mut reader).expect("read").is_none());
    }

    #[test]
    fn an_oversized_frame_is_refused() {
        let mut buffer = Vec::new();
        buffer.extend_from_slice(&((MAX_FRAME_BYTES + 1) as u32).to_le_bytes());
        let mut reader = buffer.as_slice();
        let error = read_frame(&mut reader).expect_err("too large");
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn a_truncated_frame_is_an_error() {
        let mut buffer = Vec::new();
        buffer.extend_from_slice(&10u32.to_le_bytes());
        buffer.extend_from_slice(b"short");
        let mut reader = buffer.as_slice();
        let error = read_frame(&mut reader).expect_err("truncated");
        assert_eq!(error.kind(), io::ErrorKind::UnexpectedEof);
    }

    #[test]
    fn an_empty_stream_ends_cleanly() {
        let mut reader: &[u8] = &[];
        assert!(read_frame(&mut reader).expect("read").is_none());
    }
}
