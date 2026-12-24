//! The `.mfd` container and document persistence.
//!
//! Layout (little-endian): magic `MFLD`, version `u32`, section count `u32`,
//! then per section `{tag [u8;4], offset u64, stored_len u64, raw_len u64,
//! crc32 u32, codec u8}`, then the section payloads. Offsets count from the
//! start of the file; the CRC32 covers the stored (possibly compressed)
//! bytes; codec 1 is an LZ4 block. Payloads follow the table in table order
//! without overlapping, and there are at most [`MAX_SECTIONS`] of them.

pub use file::{Container, ContainerFile, atomic_write};
pub(crate) use persist::write_document;
pub use persist::{LoadedDocument, Manifest, load_document, load_document_with, save_document};
use table::*;
mod file;
mod persist;
mod table;

use crate::document::{DocKind, Document, Tolerance};
use crate::error::{DocError, Result};
use crate::migrations::Migrations;
use crate::node::{Node, NodeId, NodeState};
use crate::product::check_instance_path;
use crate::sequence::{IN_WORK, Sequences};
use crate::units::Units;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// File magic.
pub const MAGIC: [u8; 4] = *b"MFLD";
/// Container version written and read by this build.
pub const CONTAINER_VERSION: u32 = 1;
/// Manifest section tag.
pub const MANIFEST_TAG: [u8; 4] = *b"MANI";
/// Document tree section tag.
pub const TREE_TAG: [u8; 4] = *b"TREE";

const HEADER_LEN: u64 = 12;
const ENTRY_LEN: u64 = 33;
/// Most sections a container may hold.
pub const MAX_SECTIONS: usize = 1024;
/// Largest decoded section [`Section::data`] accepts, whatever the file says.
pub const MAX_DECODED_BYTES: u64 = 1 << 30;
/// Largest decoded manifest.
const MAX_MANIFEST_BYTES: u64 = 1 << 20;
/// Highest `next_id` accepted from a file, leaving room to count upwards.
const MAX_NEXT_ID: u64 = 1 << 62;
/// An LZ4 block cannot expand by more than about this factor.
const LZ4_MAX_RATIO: u64 = 255;
/// Attempts to replace a file that another program (indexer, virus scanner)
/// briefly holds open, and the pause between them.
const RENAME_ATTEMPTS: u32 = 10;
const RENAME_PAUSE: Duration = Duration::from_millis(20);

/// How a section payload is stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Codec {
    /// Stored as is (codec byte 0).
    Raw,
    /// LZ4 block (codec byte 1).
    Lz4,
}

impl Codec {
    /// The codec byte.
    pub fn byte(self) -> u8 {
        match self {
            Self::Raw => 0,
            Self::Lz4 => 1,
        }
    }
}

fn tag_text(tag: [u8; 4]) -> String {
    String::from_utf8_lossy(&tag).into_owned()
}

/// One section, held in its stored form so that unknown sections survive a
/// re-save byte for byte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    tag: [u8; 4],
    codec: u8,
    raw_len: u64,
    stored: Vec<u8>,
}

impl Section {
    /// Encodes `data` with the codec.
    pub fn new(tag: [u8; 4], codec: Codec, data: &[u8]) -> Self {
        let stored = match codec {
            Codec::Raw => data.to_vec(),
            Codec::Lz4 => lz4_flex::block::compress(data),
        };
        Self {
            tag,
            codec: codec.byte(),
            raw_len: data.len() as u64,
            stored,
        }
    }

    /// Four-byte tag.
    pub fn tag(&self) -> [u8; 4] {
        self.tag
    }

    /// Codec byte as stored.
    pub fn codec_byte(&self) -> u8 {
        self.codec
    }

    /// Payload bytes as stored.
    pub fn stored(&self) -> &[u8] {
        &self.stored
    }

    /// The decoded payload, at most [`MAX_DECODED_BYTES`].
    ///
    /// # Errors
    /// [`DocError::UnknownCodec`] or [`DocError::Decompress`].
    pub fn data(&self) -> Result<Vec<u8>> {
        self.data_with_limit(MAX_DECODED_BYTES)
    }

    /// The decoded payload, refusing to produce more than `limit` bytes.
    ///
    /// # Errors
    /// As [`Section::data`]; a declared length that is over the limit,
    /// impossible for the stored bytes or cannot be allocated is
    /// [`DocError::Decompress`].
    pub fn data_with_limit(&self, limit: u64) -> Result<Vec<u8>> {
        let bad = || DocError::Decompress(tag_text(self.tag));
        let stored = self.stored.len() as u64;
        let possible = match self.codec {
            0 => stored,
            1 => stored.saturating_mul(LZ4_MAX_RATIO).saturating_add(16),
            codec => {
                return Err(DocError::UnknownCodec {
                    tag: tag_text(self.tag),
                    codec,
                });
            }
        };
        if self.raw_len > possible.min(limit) || (self.codec == 0 && self.raw_len != stored) {
            return Err(bad());
        }
        let len = usize::try_from(self.raw_len).map_err(|_| bad())?;
        let mut data = Vec::new();
        data.try_reserve_exact(len).map_err(|_| bad())?;
        if self.codec == 0 {
            data.extend_from_slice(&self.stored);
        } else {
            data.resize(len, 0);
            let written =
                lz4_flex::block::decompress_into(&self.stored, &mut data).map_err(|_| bad())?;
            if written != len {
                return Err(bad());
            }
        }
        Ok(data)
    }
}
