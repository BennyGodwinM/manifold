//! A stable 128-bit content hash (FNV-1a). It is part of the file format:
//! shape keys and node fingerprints are stored in `DISP` sections, so it must
//! never change. It detects change; it is not a cryptographic hash.

use std::io;

use serde::Serialize;

const OFFSET: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
const PRIME: u128 = 0x0000_0000_0100_0000_0000_0000_0000_013b;

/// Incremental FNV-1a, usable as an [`io::Write`] sink.
#[derive(Debug, Clone, Copy)]
pub struct Fnv128(u128);

impl Default for Fnv128 {
    fn default() -> Self {
        Self(OFFSET)
    }
}

impl Fnv128 {
    /// Adds bytes.
    pub fn update(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0 ^ u128::from(b)).wrapping_mul(PRIME);
        }
    }

    /// The hash of everything added so far.
    pub fn finish(self) -> u128 {
        self.0
    }
}

impl io::Write for Fnv128 {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.update(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Hash of the JSON form of a value.
///
/// # Errors
/// The value cannot be serialised.
pub fn hash_json<T: Serialize + ?Sized>(value: &T) -> Result<u128, serde_json::Error> {
    let mut h = io::BufWriter::new(Fnv128::default());
    serde_json::to_writer(&mut h, value)?;
    let h = h
        .into_inner()
        .map_err(|e| serde_json::Error::io(e.into_error()))?;
    Ok(h.finish())
}
