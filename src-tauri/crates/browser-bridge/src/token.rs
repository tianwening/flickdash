//! The secret that a native host has to send before it may talk to the app.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::time::{SystemTime, UNIX_EPOCH};

/// Builds a secret of 32 random bytes, written as hex.
///
/// The system entropy source is used when the machine has one. The
/// fallback mixes the clock, the process and the hash map seed of the
/// standard library, whose keys come from the operating system.
pub fn random_token() -> String {
    let mut bytes = [0u8; 32];
    if !fill_from_system(&mut bytes) {
        fill_fallback(&mut bytes);
    }
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

/// Reads the entropy source of the machine.
fn fill_from_system(buffer: &mut [u8]) -> bool {
    #[cfg(unix)]
    {
        use std::io::Read;
        if let Ok(mut file) = std::fs::File::open("/dev/urandom") {
            return file.read_exact(buffer).is_ok();
        }
    }
    #[cfg(not(unix))]
    {
        let _ = buffer;
    }
    false
}

/// Mixes the clock, the process and the hash seed of the standard library.
fn fill_fallback(buffer: &mut [u8]) {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos() as u64)
        .unwrap_or_default();
    for (index, chunk) in buffer.chunks_mut(8).enumerate() {
        let mut hasher = RandomState::new().build_hasher();
        hasher.write_u64(nanos);
        hasher.write_u64(index as u64);
        hasher.write_u32(std::process::id());
        chunk.copy_from_slice(&hasher.finish().to_le_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_is_long_and_hex() {
        let token = random_token();
        assert_eq!(token.len(), 64);
        assert!(token.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn two_tokens_are_not_the_same() {
        assert_ne!(random_token(), random_token());
    }
}
