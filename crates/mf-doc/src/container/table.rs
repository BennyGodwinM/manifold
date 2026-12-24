//! Reading and writing the header, the section table and the payloads.

use super::*;
use mf_diag::msg;
use mf_diag::msg::Msg;

#[derive(Debug, Clone, Copy)]
pub(super) struct Entry {
    pub(super) tag: [u8; 4],
    pub(super) offset: u64,
    pub(super) stored_len: u64,
    pub(super) raw_len: u64,
    pub(super) crc: u32,
    pub(super) codec: u8,
}

fn read_exact(r: &mut impl Read, buf: &mut [u8], what: &Msg) -> Result<()> {
    r.read_exact(buf).map_err(|e| {
        if e.kind() == io::ErrorKind::UnexpectedEof {
            DocError::Truncated(what.clone())
        } else {
            e.into()
        }
    })
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    let mut a = [0; 4];
    a.copy_from_slice(&b[at..at + 4]);
    u32::from_le_bytes(a)
}

fn u64_at(b: &[u8], at: usize) -> u64 {
    let mut a = [0; 8];
    a.copy_from_slice(&b[at..at + 8]);
    u64::from_le_bytes(a)
}

/// Reads and checks the header and section table.
pub(super) fn read_table(r: &mut (impl Read + Seek)) -> Result<Vec<Entry>> {
    let file_len = r.seek(SeekFrom::End(0))?;
    r.seek(SeekFrom::Start(0))?;
    let mut head = [0u8; HEADER_LEN as usize];
    let have = file_len.min(HEADER_LEN) as usize;
    read_exact(r, &mut head[..have], &msg!("doc.truncated.header"))?;
    let magic_len = have.min(MAGIC.len());
    if head[..magic_len] != MAGIC[..magic_len] {
        return Err(DocError::BadMagic);
    }
    if file_len < HEADER_LEN {
        return Err(DocError::Truncated(msg!("doc.truncated.header")));
    }
    let version = u32_at(&head, 4);
    if version > CONTAINER_VERSION {
        return Err(DocError::NewerContainer {
            found: version,
            supported: CONTAINER_VERSION,
        });
    }
    if version == 0 {
        return Err(DocError::UnsupportedContainer(version));
    }
    let count = u64::from(u32_at(&head, 8));
    if count > MAX_SECTIONS as u64 {
        return Err(DocError::BadSectionTable(msg!(
            "doc.file.sections",
            count = count,
            limit = MAX_SECTIONS
        )));
    }
    let table_end = HEADER_LEN + count * ENTRY_LEN;
    if table_end > file_len {
        return Err(DocError::Truncated(msg!("doc.truncated.table")));
    }
    let mut entries = Vec::new();
    let mut tags = HashSet::new();
    // Payloads follow the table in table order, so that no byte is read
    // twice and the sections together cannot exceed the file.
    let mut free_from = table_end;
    for _ in 0..count {
        let mut b = [0u8; ENTRY_LEN as usize];
        read_exact(r, &mut b, &msg!("doc.truncated.table"))?;
        let entry = Entry {
            tag: [b[0], b[1], b[2], b[3]],
            offset: u64_at(&b, 4),
            stored_len: u64_at(&b, 12),
            raw_len: u64_at(&b, 20),
            crc: u32_at(&b, 28),
            codec: b[32],
        };
        let Some(end) = entry
            .offset
            .checked_add(entry.stored_len)
            .filter(|&end| end <= file_len)
        else {
            return Err(DocError::Truncated(msg!(
                "doc.truncated.section",
                tag = tag_text(entry.tag)
            )));
        };
        if entry.offset < free_from {
            return Err(DocError::BadSectionTable(msg!(
                "doc.file.overlap",
                tag = tag_text(entry.tag)
            )));
        }
        free_from = end;
        if !tags.insert(entry.tag) {
            return Err(DocError::DuplicateSection(tag_text(entry.tag)));
        }
        entries.push(entry);
    }
    Ok(entries)
}

pub(super) fn read_section(r: &mut (impl Read + Seek), e: &Entry) -> Result<Section> {
    let what = msg!("doc.truncated.section", tag = tag_text(e.tag));
    let len = usize::try_from(e.stored_len).map_err(|_| DocError::Truncated(what.clone()))?;
    r.seek(SeekFrom::Start(e.offset))?;
    // `len` was checked against the file size when the table was read.
    let mut stored = Vec::new();
    stored
        .try_reserve_exact(len)
        .map_err(|_| io::Error::from(io::ErrorKind::OutOfMemory))?;
    stored.resize(len, 0);
    read_exact(r, &mut stored, &what)?;
    if crc32fast::hash(&stored) != e.crc {
        return Err(DocError::CrcMismatch(tag_text(e.tag)));
    }
    Ok(Section {
        tag: e.tag,
        codec: e.codec,
        raw_len: e.raw_len,
        stored,
    })
}

pub(super) fn write_sections(
    w: &mut (impl Write + ?Sized),
    sections: &[&Section],
) -> io::Result<()> {
    let count = u32::try_from(sections.len())
        .ok()
        .filter(|&n| n as usize <= MAX_SECTIONS)
        .ok_or_else(|| {
            let message = mf_diag::msg!("doc.file.too_many_sections");
            io::Error::new(io::ErrorKind::InvalidInput, message)
        })?;
    w.write_all(&MAGIC)?;
    w.write_all(&CONTAINER_VERSION.to_le_bytes())?;
    w.write_all(&count.to_le_bytes())?;
    let mut offset = HEADER_LEN + u64::from(count) * ENTRY_LEN;
    for s in sections {
        let len = s.stored.len() as u64;
        w.write_all(&s.tag)?;
        w.write_all(&offset.to_le_bytes())?;
        w.write_all(&len.to_le_bytes())?;
        w.write_all(&s.raw_len.to_le_bytes())?;
        w.write_all(&crc32fast::hash(&s.stored).to_le_bytes())?;
        w.write_all(&[s.codec])?;
        offset += len;
    }
    for s in sections {
        w.write_all(&s.stored)?;
    }
    Ok(())
}
