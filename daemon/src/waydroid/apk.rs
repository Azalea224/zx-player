//! Reads an APK's package name, so `InstallApk` knows which package to wait for
//! (docs/waydroid-integration.md §6.13).
//!
//! An APK is a zip archive. Its `AndroidManifest.xml` is Android binary XML: a
//! string pool followed by one chunk per XML node. The package name is the
//! un-namespaced `package` attribute of the root `<manifest>` element. Only what
//! that needs is parsed, and every offset is bounds-checked, so a malformed file
//! is an error and never a panic.
//!
//! The same zip reader lists and unpacks the members of an archive that
//! holds several APKs (`bundle.rs`), and reads which split an APK is.

use std::fs::File;
use std::os::unix::fs::FileExt;
use std::path::Path;

const MANIFEST: &[u8] = b"AndroidManifest.xml";
/// Upper bounds for what is read into memory. Real manifests are a few KiB to a few MiB.
const MAX_MANIFEST: usize = 16 << 20;
const MAX_CENTRAL_DIR: u64 = 64 << 20;

// Zip records (APPNOTE.TXT §4.3).
const EOCD_SIG: u32 = 0x0605_4b50;
const EOCD_LEN: usize = 22;
const EOCD64_LOCATOR_SIG: u32 = 0x0706_4b50;
const EOCD64_LOCATOR_LEN: usize = 20;
const EOCD64_SIG: u32 = 0x0606_4b50;
const EOCD64_LEN: usize = 56;
const CENTRAL_SIG: u32 = 0x0201_4b50;
const CENTRAL_LEN: usize = 46;
const LOCAL_SIG: u32 = 0x0403_4b50;
const LOCAL_LEN: usize = 30;
const ZIP64_EXTRA: u16 = 0x0001;
const SATURATED16: u16 = 0xFFFF;
const SATURATED32: u32 = 0xFFFF_FFFF;

// Binary XML (frameworks/base ResourceTypes.h).
const RES_XML_TYPE: u16 = 0x0003;
const RES_STRING_POOL_TYPE: u16 = 0x0001;
const RES_XML_START_ELEMENT_TYPE: u16 = 0x0102;
const STRING_POOL_HEADER_LEN: usize = 28;
const UTF8_FLAG: u32 = 1 << 8;
const NO_INDEX: u32 = 0xFFFF_FFFF;
const ATTRIBUTE_LEN: usize = 20;
const TYPE_STRING: u8 = 0x03;

#[derive(Debug, thiserror::Error)]
pub enum ApkError {
    #[error("{0}")]
    Io(std::io::Error),
    #[error("not a regular file")]
    NotAFile,
    #[error("not a valid APK ({0})")]
    Invalid(String),
}

fn invalid(why: impl Into<String>) -> ApkError {
    ApkError::Invalid(why.into())
}

trait OrInvalid<T> {
    fn or_invalid(self, why: &str) -> Result<T, ApkError>;
}

impl<T> OrInvalid<T> for Option<T> {
    fn or_invalid(self, why: &str) -> Result<T, ApkError> {
        self.ok_or_else(|| invalid(why))
    }
}

/// Little-endian reads that return `None` past the end instead of panicking.
trait Le {
    fn u16_at(&self, off: usize) -> Option<u16>;
    fn u32_at(&self, off: usize) -> Option<u32>;
    fn u64_at(&self, off: usize) -> Option<u64>;
}

impl Le for [u8] {
    fn u16_at(&self, off: usize) -> Option<u16> {
        let b = self.get(off..off.checked_add(2)?)?;
        Some(u16::from_le_bytes([b[0], b[1]]))
    }
    fn u32_at(&self, off: usize) -> Option<u32> {
        let b = self.get(off..off.checked_add(4)?)?;
        Some(u32::from_le_bytes(b.try_into().ok()?))
    }
    fn u64_at(&self, off: usize) -> Option<u64> {
        let b = self.get(off..off.checked_add(8)?)?;
        Some(u64::from_le_bytes(b.try_into().ok()?))
    }
}

/// Random access to the archive: a file, or a byte slice in tests.
trait Source {
    fn size(&self) -> u64;
    fn read_at(&self, off: u64, len: usize) -> Result<Vec<u8>, ApkError>;
}

struct FileSource {
    file: File,
    size: u64,
}

impl Source for FileSource {
    fn size(&self) -> u64 {
        self.size
    }
    fn read_at(&self, off: u64, len: usize) -> Result<Vec<u8>, ApkError> {
        let mut buf = vec![0; len];
        self.file.read_exact_at(&mut buf, off).map_err(|e| {
            if e.kind() == std::io::ErrorKind::UnexpectedEof {
                invalid("truncated zip archive")
            } else {
                ApkError::Io(e)
            }
        })?;
        Ok(buf)
    }
}

impl Source for &[u8] {
    fn size(&self) -> u64 {
        self.len() as u64
    }
    fn read_at(&self, off: u64, len: usize) -> Result<Vec<u8>, ApkError> {
        let start = usize::try_from(off).ok();
        start
            .and_then(|s| self.get(s..s.checked_add(len)?))
            .map(<[u8]>::to_vec)
            .or_invalid("truncated zip archive")
    }
}

/// The package name declared in the APK at `path`.
pub fn package_name(path: &Path) -> Result<String, ApkError> {
    package_name_from(&open(path)?)
}

fn package_name_from(src: &dyn Source) -> Result<String, ApkError> {
    manifest_package(&read_entry(src, MANIFEST)?)
}

/// The package an APK declares, and the split it is of that package: `None`
/// for a base APK, the manifest's `split` attribute (such as
/// `config.arm64_v8a`) for a split.
pub fn identity(path: &Path) -> Result<(String, Option<String>), ApkError> {
    let src = open(path)?;
    let xml = read_entry(&src, MANIFEST)?;
    Ok((manifest_package(&xml)?, manifest_attribute(&xml, "split")?))
}

fn open(path: &Path) -> Result<FileSource, ApkError> {
    // stat before open: opening a FIFO for reading would block.
    let meta = std::fs::metadata(path).map_err(ApkError::Io)?;
    if !meta.is_file() {
        return Err(ApkError::NotAFile);
    }
    let file = File::open(path).map_err(ApkError::Io)?;
    Ok(FileSource {
        file,
        size: meta.len(),
    })
}

/// A member of a zip archive, as its central directory describes it: for
/// the archives that hold several APKs (`bundle.rs`).
#[derive(Debug, Clone)]
pub struct Member {
    /// As the archive spells it. Never used as a path.
    pub name: Vec<u8>,
    /// Its size once unpacked, as the archive says.
    pub size: u64,
    entry: Entry,
}

/// The members of the zip archive at `path`, in the central directory's
/// order, and no more than `most` of them.
pub fn members(path: &Path, most: usize) -> Result<Vec<Member>, ApkError> {
    members_from(&open(path)?, most)
}

fn members_from(src: &dyn Source, most: usize) -> Result<Vec<Member>, ApkError> {
    let mut all = Vec::new();
    walk_entries(src, |name, entry| {
        if all.len() >= most {
            return Err(invalid("the archive holds too many files"));
        }
        let entry = entry()?;
        all.push(Member {
            name: name.to_vec(),
            size: entry.uncompressed,
            entry,
        });
        Ok(None::<()>)
    })?;
    Ok(all)
}

/// Unpacks `member` of the archive at `path` into the new file `to`,
/// which must not exist. Exactly the size the archive says: a member that
/// unpacks to more or less is an error, so nothing grows past what was
/// counted. The checksum isn't compared.
pub fn extract(path: &Path, member: &Member, to: &Path) -> Result<(), ApkError> {
    let src = open(path)?;
    let mut out = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(to)
        .map_err(ApkError::Io)?;
    extract_from(&src, member, &mut out)
}

const CHUNK: usize = 256 << 10;

fn extract_from(
    src: &dyn Source,
    member: &Member,
    out: &mut dyn std::io::Write,
) -> Result<(), ApkError> {
    use miniz_oxide::inflate::stream::{inflate, InflateState};
    use miniz_oxide::{DataFormat, MZError, MZFlush, MZStatus};

    let entry = &member.entry;
    if entry.flags & 1 != 0 {
        return Err(invalid("a file in the archive is encrypted"));
    }
    if !matches!(entry.method, 0 | 8) {
        return Err(invalid(format!(
            "a file in the archive uses unsupported compression method {}",
            entry.method
        )));
    }
    let wrong_size = || invalid("a file in the archive isn't the size the archive says");
    if entry.method == 0 && entry.compressed != entry.uncompressed {
        return Err(wrong_size());
    }
    let mut at = data_offset(src, entry)?;
    let mut left = entry.compressed;
    let mut written = 0u64;
    let mut state = (entry.method == 8).then(|| InflateState::new_boxed(DataFormat::Raw));
    let mut buf = vec![0u8; CHUNK];
    let mut ended = state.is_none();
    while left > 0 {
        let chunk = src.read_at(at, left.min(CHUNK as u64) as usize)?;
        at += chunk.len() as u64;
        left -= chunk.len() as u64;
        let Some(state) = state.as_mut() else {
            out.write_all(&chunk).map_err(ApkError::Io)?;
            written += chunk.len() as u64;
            continue;
        };
        let mut input = &chunk[..];
        while !ended {
            let step = inflate(state, input, &mut buf, MZFlush::None);
            input = &input[step.bytes_consumed..];
            written += step.bytes_written as u64;
            if written > entry.uncompressed {
                return Err(wrong_size());
            }
            out.write_all(&buf[..step.bytes_written])
                .map_err(ApkError::Io)?;
            match step.status {
                Ok(MZStatus::StreamEnd) => ended = true,
                // Buf: no progress was possible, which is told apart below.
                Ok(_) | Err(MZError::Buf) => {}
                Err(_) => return Err(invalid("a file in the archive is corrupt")),
            }
            if step.bytes_consumed == 0 && step.bytes_written == 0 && !ended {
                if input.is_empty() {
                    // It wants the next chunk.
                    break;
                }
                return Err(invalid("a file in the archive is corrupt"));
            }
        }
        if ended {
            break;
        }
    }
    if !ended {
        return Err(invalid("a file in the archive is cut short"));
    }
    if written != entry.uncompressed {
        return Err(wrong_size());
    }
    out.flush().map_err(ApkError::Io)
}

// The APK Signing Block (source.android.com, "APK Signature Scheme v2").
const SIG_BLOCK_MAGIC: &[u8] = b"APK Sig Block 42";
const SIG_BLOCK_FOOTER_LEN: u64 = 24;
/// The signing blocks of real APKs are a few KiB; padded ones a few MiB.
const MAX_SIG_BLOCK: u64 = 64 << 20;
const SIG_V2: u32 = 0x7109_871a;
const SIG_V3: u32 = 0xf053_68c0;
const SIG_V31: u32 = 0x1b93_ad61;

/// Every signer's certificates (DER) in the APK's v2, v3 and v3.1
/// signatures, in the file's order: who the APK says signed it. Nothing is
/// verified here. Android checks the signatures against these certificates
/// when it installs the file, so the block is found the way Android finds
/// it (`ApkSigningBlockUtils`), and an APK where it can't be found that way
/// is an error: Android would fall back to the v1 signature, which this
/// doesn't read.
pub fn signing_certificates(path: &Path) -> Result<Vec<Vec<u8>>, ApkError> {
    let meta = std::fs::metadata(path).map_err(ApkError::Io)?;
    if !meta.is_file() {
        return Err(ApkError::NotAFile);
    }
    let file = File::open(path).map_err(ApkError::Io)?;
    signing_certificates_from(&FileSource {
        file,
        size: meta.len(),
    })
}

fn signing_certificates_from(src: &dyn Source) -> Result<Vec<Vec<u8>>, ApkError> {
    let block = signing_block(src)?;
    let corrupt = "corrupt APK signing block";
    let mut certs = Vec::new();
    let mut schemes = 0;
    let mut rest = &block[..];
    // Pairs of a 64-bit length and that many bytes: a 32-bit id, then a value.
    while !rest.is_empty() {
        let len = rest.u64_at(0).or_invalid(corrupt)?;
        let len = usize::try_from(len).ok().or_invalid(corrupt)?;
        let pair = rest
            .get(8..8usize.checked_add(len).or_invalid(corrupt)?)
            .or_invalid(corrupt)?;
        let id = pair.u32_at(0).or_invalid(corrupt)?;
        if matches!(id, SIG_V2 | SIG_V3 | SIG_V31) {
            schemes += 1;
            let before = certs.len();
            scheme_certificates(&pair[4..], &mut certs)?;
            if certs.len() == before {
                return Err(invalid("an APK signature without a signer"));
            }
        }
        rest = &rest[8 + len..];
    }
    if schemes == 0 {
        return Err(invalid("no v2 or v3 signature"));
    }
    Ok(certs)
}

/// The pairs of the APK Signing Block, which lies right before the central
/// directory.
fn signing_block(src: &dyn Source) -> Result<Vec<u8>, ApkError> {
    let none = "no APK signing block";
    let size = src.size();
    let tail_len = size.min((EOCD_LEN + usize::from(u16::MAX)) as u64) as usize;
    if tail_len < EOCD_LEN {
        return Err(invalid("too short for a zip archive"));
    }
    let tail_start = size - tail_len as u64;
    let tail = src.read_at(tail_start, tail_len)?;
    // The record nearest the end whose comment ends the file.
    let pos = (0..=tail_len - EOCD_LEN)
        .rev()
        .find(|&p| {
            tail.u32_at(p) == Some(EOCD_SIG)
                && tail
                    .u16_at(p + 20)
                    .is_some_and(|comment| p + EOCD_LEN + usize::from(comment) == tail_len)
        })
        .or_invalid("no zip end-of-central-directory record")?;
    let eocd_at = tail_start + pos as u64;
    if eocd_at >= EOCD64_LOCATOR_LEN as u64 {
        let locator = src.read_at(eocd_at - EOCD64_LOCATOR_LEN as u64, EOCD64_LOCATOR_LEN)?;
        if locator.u32_at(0) == Some(EOCD64_LOCATOR_SIG) {
            return Err(invalid("a zip64 APK, whose signature Android doesn't read"));
        }
    }
    let cd_size = u64::from(tail.u32_at(pos + 12).or_invalid(none)?);
    let cd_at = u64::from(tail.u32_at(pos + 16).or_invalid(none)?);
    if cd_at + cd_size != eocd_at {
        return Err(invalid(
            "the zip central directory doesn't end at its end record",
        ));
    }
    if cd_at < SIG_BLOCK_FOOTER_LEN + 8 {
        return Err(invalid(none));
    }
    // The block: its size, the pairs, its size again, the magic. The sizes
    // count everything but the first size field.
    let footer = src.read_at(cd_at - SIG_BLOCK_FOOTER_LEN, SIG_BLOCK_FOOTER_LEN as usize)?;
    if footer.get(8..) != Some(SIG_BLOCK_MAGIC) {
        return Err(invalid(none));
    }
    let block_size = footer.u64_at(0).or_invalid(none)?;
    if !(SIG_BLOCK_FOOTER_LEN..=MAX_SIG_BLOCK).contains(&block_size) || block_size + 8 > cd_at {
        return Err(invalid("corrupt APK signing block"));
    }
    let start = cd_at - block_size - 8;
    if src.read_at(start, 8)?.u64_at(0) != Some(block_size) {
        return Err(invalid("corrupt APK signing block"));
    }
    src.read_at(start + 8, (block_size - SIG_BLOCK_FOOTER_LEN) as usize)
}

/// The next 32-bit-length-prefixed field of `data`, and what follows it.
fn prefixed(data: &[u8]) -> Result<(&[u8], &[u8]), ApkError> {
    let corrupt = "corrupt APK signature";
    let len = data.u32_at(0).or_invalid(corrupt)? as usize;
    let end = 4usize.checked_add(len).or_invalid(corrupt)?;
    let field = data.get(4..end).or_invalid(corrupt)?;
    Ok((field, &data[end..]))
}

/// Appends the certificates of every signer in a v2 or v3 scheme block. In
/// both, a signer starts with its signed data, and that with the digests
/// and then the certificates.
fn scheme_certificates(value: &[u8], certs: &mut Vec<Vec<u8>>) -> Result<(), ApkError> {
    let (mut signers, _) = prefixed(value)?;
    while !signers.is_empty() {
        let (signer, next) = prefixed(signers)?;
        signers = next;
        let (signed_data, _) = prefixed(signer)?;
        let (_digests, after) = prefixed(signed_data)?;
        let (mut list, _) = prefixed(after)?;
        if list.is_empty() {
            return Err(invalid("an APK signer without a certificate"));
        }
        while !list.is_empty() {
            let (cert, next) = prefixed(list)?;
            list = next;
            certs.push(cert.to_vec());
        }
    }
    Ok(())
}

struct CentralDir {
    offset: u64,
    size: u64,
}

/// Locate the central directory from the end-of-central-directory record,
/// which ends the file (followed only by its comment), or its zip64 variant.
fn central_dir(src: &dyn Source) -> Result<CentralDir, ApkError> {
    let size = src.size();
    let tail_len = size.min((EOCD_LEN + usize::from(u16::MAX)) as u64) as usize;
    if tail_len < EOCD_LEN {
        return Err(invalid("too short for a zip archive"));
    }
    let tail_start = size - tail_len as u64;
    let tail = src.read_at(tail_start, tail_len)?;
    let pos = (0..=tail_len - EOCD_LEN)
        .rev()
        .find(|&p| {
            tail.u32_at(p) == Some(EOCD_SIG)
                && tail
                    .u16_at(p + 20)
                    .is_some_and(|comment| p + EOCD_LEN + usize::from(comment) == tail_len)
        })
        .or_invalid("no zip end-of-central-directory record")?;
    let eocd = &tail[pos..];
    let entries = eocd.u16_at(10).or_invalid("corrupt zip archive")?;
    let mut dir = CentralDir {
        size: eocd.u32_at(12).or_invalid("corrupt zip archive")?.into(),
        offset: eocd.u32_at(16).or_invalid("corrupt zip archive")?.into(),
    };
    let saturated = entries == SATURATED16
        || dir.size == u64::from(SATURATED32)
        || dir.offset == u64::from(SATURATED32);
    let eocd_at = tail_start + pos as u64;
    if saturated && eocd_at >= EOCD64_LOCATOR_LEN as u64 {
        let locator = src.read_at(eocd_at - EOCD64_LOCATOR_LEN as u64, EOCD64_LOCATOR_LEN)?;
        // Without a locator the saturated values are real (e.g. exactly 65535 entries).
        if locator.u32_at(0) == Some(EOCD64_LOCATOR_SIG) {
            let at = locator.u64_at(8).or_invalid("corrupt zip64 locator")?;
            let rec = src.read_at(at, EOCD64_LEN)?;
            if rec.u32_at(0) != Some(EOCD64_SIG) {
                return Err(invalid("corrupt zip64 end-of-central-directory record"));
            }
            dir.size = rec.u64_at(40).or_invalid("corrupt zip64 record")?;
            dir.offset = rec.u64_at(48).or_invalid("corrupt zip64 record")?;
        }
    }
    Ok(dir)
}

#[derive(Debug, Clone)]
struct Entry {
    flags: u16,
    method: u16,
    compressed: u64,
    uncompressed: u64,
    local_offset: u64,
}

/// Every entry of the central directory, in its order, until `each`
/// returns something.
fn walk_entries<T>(
    src: &dyn Source,
    mut each: impl FnMut(&[u8], &dyn Fn() -> Result<Entry, ApkError>) -> Result<Option<T>, ApkError>,
) -> Result<Option<T>, ApkError> {
    let dir = central_dir(src)?;
    if dir.size > MAX_CENTRAL_DIR {
        return Err(invalid("zip central directory is too large"));
    }
    if dir
        .offset
        .checked_add(dir.size)
        .map_or(true, |end| end > src.size())
    {
        return Err(invalid("zip central directory lies outside the file"));
    }
    let cd = src.read_at(dir.offset, dir.size as usize)?;
    let corrupt = "corrupt zip central directory";
    let mut p = 0;
    while p < cd.len() {
        if cd.u32_at(p) != Some(CENTRAL_SIG) {
            return Err(invalid(corrupt));
        }
        let name_len = usize::from(cd.u16_at(p + 28).or_invalid(corrupt)?);
        let extra_len = usize::from(cd.u16_at(p + 30).or_invalid(corrupt)?);
        let comment_len = usize::from(cd.u16_at(p + 32).or_invalid(corrupt)?);
        let name_at = p + CENTRAL_LEN;
        let extra_at = name_at + name_len;
        let name = cd.get(name_at..extra_at).or_invalid(corrupt)?;
        let entry = || {
            let mut entry = Entry {
                flags: cd.u16_at(p + 8).or_invalid(corrupt)?,
                method: cd.u16_at(p + 10).or_invalid(corrupt)?,
                compressed: cd.u32_at(p + 20).or_invalid(corrupt)?.into(),
                uncompressed: cd.u32_at(p + 24).or_invalid(corrupt)?.into(),
                local_offset: cd.u32_at(p + 42).or_invalid(corrupt)?.into(),
            };
            let extra = cd.get(extra_at..extra_at + extra_len).or_invalid(corrupt)?;
            apply_zip64_extra(&mut entry, extra);
            Ok(entry)
        };
        if let Some(found) = each(name, &entry)? {
            return Ok(Some(found));
        }
        p = extra_at + extra_len + comment_len;
    }
    Ok(None)
}

fn find_entry(src: &dyn Source, name: &[u8]) -> Result<Entry, ApkError> {
    walk_entries(src, |entry_name, entry| {
        if entry_name == name {
            entry().map(Some)
        } else {
            Ok(None)
        }
    })?
    .or_invalid("no AndroidManifest.xml")
}

/// The zip64 extra field holds the real value of each saturated field, in this
/// order: uncompressed size, compressed size, local header offset.
fn apply_zip64_extra(entry: &mut Entry, mut extra: &[u8]) {
    while let (Some(id), Some(len)) = (extra.u16_at(0), extra.u16_at(2)) {
        let Some(body) = extra.get(4..4 + usize::from(len)) else {
            return;
        };
        if id == ZIP64_EXTRA {
            let mut values = body.chunks_exact(8).map(|c| c.u64_at(0));
            for field in [
                &mut entry.uncompressed,
                &mut entry.compressed,
                &mut entry.local_offset,
            ] {
                if *field == u64::from(SATURATED32) {
                    match values.next().flatten() {
                        Some(v) => *field = v,
                        None => return,
                    }
                }
            }
            return;
        }
        extra = &extra[4 + usize::from(len)..];
    }
}

/// Where an entry's data starts: behind its local header.
fn data_offset(src: &dyn Source, entry: &Entry) -> Result<u64, ApkError> {
    let local = src.read_at(entry.local_offset, LOCAL_LEN)?;
    if local.u32_at(0) != Some(LOCAL_SIG) {
        return Err(invalid("corrupt zip local header"));
    }
    let name_len = local.u16_at(26).or_invalid("corrupt zip local header")?;
    let extra_len = local.u16_at(28).or_invalid("corrupt zip local header")?;
    entry
        .local_offset
        .checked_add(LOCAL_LEN as u64 + u64::from(name_len) + u64::from(extra_len))
        .or_invalid("corrupt zip local header")
}

fn read_entry(src: &dyn Source, name: &[u8]) -> Result<Vec<u8>, ApkError> {
    let entry = find_entry(src, name)?;
    if entry.flags & 1 != 0 {
        return Err(invalid("AndroidManifest.xml is encrypted"));
    }
    if entry.compressed > MAX_MANIFEST as u64 || entry.uncompressed > MAX_MANIFEST as u64 {
        return Err(invalid("AndroidManifest.xml is too large"));
    }
    let data = src.read_at(data_offset(src, &entry)?, entry.compressed as usize)?;
    match entry.method {
        0 => Ok(data),
        8 => miniz_oxide::inflate::decompress_to_vec_with_limit(&data, MAX_MANIFEST)
            .map_err(|e| invalid(format!("AndroidManifest.xml: {e}"))),
        m => Err(invalid(format!(
            "AndroidManifest.xml uses unsupported compression method {m}"
        ))),
    }
}

/// A binary XML string pool chunk.
struct StringPool<'a> {
    chunk: &'a [u8],
    count: usize,
    offsets_at: usize,
    strings_at: usize,
    utf8: bool,
}

impl<'a> StringPool<'a> {
    fn parse(chunk: &'a [u8], header_len: usize) -> Option<Self> {
        let count = chunk.u32_at(8)? as usize;
        let flags = chunk.u32_at(16)?;
        let strings_at = chunk.u32_at(20)? as usize;
        let offsets_end = header_len.checked_add(count.checked_mul(4)?)?;
        if header_len < STRING_POOL_HEADER_LEN
            || offsets_end > chunk.len()
            || strings_at > chunk.len()
        {
            return None;
        }
        Some(StringPool {
            chunk,
            count,
            offsets_at: header_len,
            strings_at,
            utf8: flags & UTF8_FLAG != 0,
        })
    }

    fn get(&self, index: u32) -> Option<String> {
        let index = index as usize;
        if index >= self.count {
            return None;
        }
        let off = self.chunk.u32_at(self.offsets_at + index * 4)? as usize;
        let s = self.chunk.get(self.strings_at.checked_add(off)?..)?;
        if self.utf8 {
            // UTF-16 length, then UTF-8 byte length, each 1 or 2 bytes.
            let (_, skip) = utf8_len(s)?;
            let (len, skip2) = utf8_len(s.get(skip..)?)?;
            let start = skip + skip2;
            let bytes = s.get(start..start.checked_add(len)?)?;
            Some(String::from_utf8_lossy(bytes).into_owned())
        } else {
            // Length in UTF-16 units, 1 or 2 units.
            let (len, start) = utf16_len(s)?;
            let bytes = s.get(start..start.checked_add(len.checked_mul(2)?)?)?;
            let units: Vec<u16> = bytes
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            Some(String::from_utf16_lossy(&units))
        }
    }
}

fn utf8_len(s: &[u8]) -> Option<(usize, usize)> {
    let b0 = usize::from(*s.first()?);
    if b0 & 0x80 == 0 {
        Some((b0, 1))
    } else {
        Some((((b0 & 0x7F) << 8) | usize::from(*s.get(1)?), 2))
    }
}

fn utf16_len(s: &[u8]) -> Option<(usize, usize)> {
    let u0 = usize::from(s.u16_at(0)?);
    if u0 & 0x8000 == 0 {
        Some((u0, 2))
    } else {
        Some((((u0 & 0x7FFF) << 16) | usize::from(s.u16_at(2)?), 4))
    }
}

/// The `package` attribute of the root `<manifest>` element of a binary XML document.
fn manifest_package(xml: &[u8]) -> Result<String, ApkError> {
    manifest_attribute(xml, "package")?.or_invalid("the manifest has no package attribute")
}

/// An un-namespaced string attribute of the root `<manifest>` element of a
/// binary XML document, or `None` where it has none of that name.
fn manifest_attribute(xml: &[u8], wanted: &str) -> Result<Option<String>, ApkError> {
    let corrupt = "corrupt AndroidManifest.xml";
    if xml.u16_at(0) != Some(RES_XML_TYPE) {
        return Err(invalid("AndroidManifest.xml is not binary XML"));
    }
    let header_len = usize::from(xml.u16_at(2).or_invalid(corrupt)?);
    let end = (xml.u32_at(4).or_invalid(corrupt)? as usize).min(xml.len());
    if header_len < 8 {
        return Err(invalid(corrupt));
    }
    let mut pool = None;
    let mut p = header_len;
    while p.checked_add(8).is_some_and(|h| h <= end) {
        let kind = xml.u16_at(p).or_invalid(corrupt)?;
        let chunk_header = usize::from(xml.u16_at(p + 2).or_invalid(corrupt)?);
        let chunk_len = xml.u32_at(p + 4).or_invalid(corrupt)? as usize;
        if chunk_len < 8 || chunk_header < 8 || chunk_header > chunk_len {
            return Err(invalid(corrupt));
        }
        let chunk = p
            .checked_add(chunk_len)
            .filter(|&e| e <= end)
            .and_then(|e| xml.get(p..e))
            .or_invalid(corrupt)?;
        match kind {
            RES_STRING_POOL_TYPE if pool.is_none() => {
                pool = Some(StringPool::parse(chunk, chunk_header).or_invalid(corrupt)?);
            }
            RES_XML_START_ELEMENT_TYPE => {
                let pool = pool
                    .as_ref()
                    .or_invalid("AndroidManifest.xml has no string pool")?;
                return root_attribute(&chunk[chunk_header..], pool, wanted);
            }
            _ => {}
        }
        p += chunk_len;
    }
    Err(invalid("AndroidManifest.xml has no root element"))
}

/// `ext` is the root element's `ResXMLTree_attrExt` followed by its attributes.
fn root_attribute(ext: &[u8], pool: &StringPool, wanted: &str) -> Result<Option<String>, ApkError> {
    let corrupt = "corrupt AndroidManifest.xml";
    let name = ext.u32_at(4).or_invalid(corrupt)?;
    if pool.get(name).as_deref() != Some("manifest") {
        return Err(invalid("the root element is not <manifest>"));
    }
    let attrs_at = usize::from(ext.u16_at(8).or_invalid(corrupt)?);
    let attr_len = usize::from(ext.u16_at(10).or_invalid(corrupt)?);
    let count = usize::from(ext.u16_at(12).or_invalid(corrupt)?);
    if attr_len < ATTRIBUTE_LEN {
        return Err(invalid(corrupt));
    }
    for i in 0..count {
        let at = attrs_at + i * attr_len;
        let attr = ext.get(at..at + ATTRIBUTE_LEN).or_invalid(corrupt)?;
        let ns = attr.u32_at(0).or_invalid(corrupt)?;
        let name = attr.u32_at(4).or_invalid(corrupt)?;
        if ns != NO_INDEX || pool.get(name).as_deref() != Some(wanted) {
            continue;
        }
        // The raw string value, else a typed string value.
        let raw = attr.u32_at(8).or_invalid(corrupt)?;
        let value = if raw != NO_INDEX {
            pool.get(raw)
        } else if attr[15] == TYPE_STRING {
            pool.get(attr.u32_at(16).or_invalid(corrupt)?)
        } else {
            None
        };
        return value
            .filter(|v| !v.is_empty())
            .map(Some)
            .ok_or_else(|| invalid(format!("the manifest's {wanted} attribute is not a string")));
    }
    Ok(None)
}

/// Builders for synthetic APKs, shared with the app-operation tests.
#[cfg(test)]
pub(crate) mod testutil {
    use super::*;

    fn push16(v: &mut Vec<u8>, x: u16) {
        v.extend_from_slice(&x.to_le_bytes());
    }
    fn push32(v: &mut Vec<u8>, x: u32) {
        v.extend_from_slice(&x.to_le_bytes());
    }

    fn string_pool(strings: &[&str], utf8: bool) -> Vec<u8> {
        let mut data = Vec::new();
        let mut offsets = Vec::new();
        for s in strings {
            offsets.push(data.len() as u32);
            if utf8 {
                for len in [s.encode_utf16().count(), s.len()] {
                    if len < 0x80 {
                        data.push(len as u8);
                    } else {
                        data.push(0x80 | (len >> 8) as u8);
                        data.push(len as u8);
                    }
                }
                data.extend_from_slice(s.as_bytes());
                data.push(0);
            } else {
                let units: Vec<u16> = s.encode_utf16().collect();
                if units.len() < 0x8000 {
                    push16(&mut data, units.len() as u16);
                } else {
                    push16(&mut data, 0x8000 | (units.len() >> 16) as u16);
                    push16(&mut data, units.len() as u16);
                }
                for u in units {
                    push16(&mut data, u);
                }
                push16(&mut data, 0);
            }
        }
        while data.len() % 4 != 0 {
            data.push(0);
        }
        let strings_at = STRING_POOL_HEADER_LEN + 4 * strings.len();
        let mut chunk = Vec::new();
        push16(&mut chunk, RES_STRING_POOL_TYPE);
        push16(&mut chunk, STRING_POOL_HEADER_LEN as u16);
        push32(&mut chunk, (strings_at + data.len()) as u32);
        push32(&mut chunk, strings.len() as u32);
        push32(&mut chunk, 0); // styles
        push32(&mut chunk, if utf8 { UTF8_FLAG } else { 0 });
        push32(&mut chunk, strings_at as u32);
        push32(&mut chunk, 0);
        for o in offsets {
            push32(&mut chunk, o);
        }
        chunk.extend_from_slice(&data);
        chunk
    }

    fn attribute(v: &mut Vec<u8>, ns: u32, name: u32, raw: u32, data_type: u8, data: u32) {
        push32(v, ns);
        push32(v, name);
        push32(v, raw);
        push16(v, 8);
        v.push(0);
        v.push(data_type);
        push32(v, data);
    }

    /// `<manifest xmlns:android=… android:versionCode="1" package="…">` as
    /// binary XML, laid out the way aapt2 does: resource map, namespace, element.
    pub fn manifest_xml(root: &str, package: Option<&str>, utf8: bool) -> Vec<u8> {
        manifest_xml_of(root, package, None, utf8)
    }

    /// The same, with a `split="…"` attribute where `split` is given.
    pub fn manifest_xml_of(
        root: &str,
        package: Option<&str>,
        split: Option<&str>,
        utf8: bool,
    ) -> Vec<u8> {
        const URI: &str = "http://schemas.android.com/apk/res/android";
        let pkg = package.unwrap_or("");
        let strings = [
            "versionCode",
            "package",
            "android",
            URI,
            root,
            pkg,
            "split",
            split.unwrap_or(""),
        ];
        let (version_code, package_attr, prefix, uri, root_name, value) = (0, 1, 2, 3, 4, 5);
        let (split_attr, split_value) = (6, 7);

        let mut body = string_pool(&strings, utf8);
        // Resource map: versionCode's attribute id.
        push16(&mut body, 0x0180);
        push16(&mut body, 8);
        push32(&mut body, 12);
        push32(&mut body, 0x0101_021b);
        // Start namespace.
        push16(&mut body, 0x0100);
        push16(&mut body, 16);
        push32(&mut body, 24);
        push32(&mut body, 1);
        push32(&mut body, NO_INDEX);
        push32(&mut body, prefix);
        push32(&mut body, uri);
        // Start element.
        let attrs = 1 + usize::from(package.is_some()) + usize::from(split.is_some());
        push16(&mut body, RES_XML_START_ELEMENT_TYPE);
        push16(&mut body, 16);
        push32(&mut body, (16 + 20 + ATTRIBUTE_LEN * attrs) as u32);
        push32(&mut body, 1);
        push32(&mut body, NO_INDEX);
        push32(&mut body, NO_INDEX);
        push32(&mut body, root_name);
        push16(&mut body, 20);
        push16(&mut body, ATTRIBUTE_LEN as u16);
        push16(&mut body, attrs as u16);
        push16(&mut body, 0);
        push16(&mut body, 0);
        push16(&mut body, 0);
        attribute(&mut body, uri, version_code, NO_INDEX, 0x10, 1);
        if package.is_some() {
            attribute(&mut body, NO_INDEX, package_attr, value, TYPE_STRING, value);
        }
        if split.is_some() {
            attribute(
                &mut body,
                NO_INDEX,
                split_attr,
                split_value,
                TYPE_STRING,
                split_value,
            );
        }

        let mut xml = Vec::new();
        push16(&mut xml, RES_XML_TYPE);
        push16(&mut xml, 8);
        push32(&mut xml, (8 + body.len()) as u32);
        xml.extend_from_slice(&body);
        xml
    }

    /// A zip archive of `(name, data, deflate)` entries with an optional comment.
    pub fn zip(entries: &[(&str, &[u8], bool)], comment: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut central = Vec::new();
        for (name, data, deflate) in entries {
            let stored = if *deflate {
                miniz_oxide::deflate::compress_to_vec(data, 6)
            } else {
                data.to_vec()
            };
            let method: u16 = if *deflate { 8 } else { 0 };
            let offset = out.len() as u32;
            push32(&mut out, LOCAL_SIG);
            push16(&mut out, 20);
            push16(&mut out, 0);
            push16(&mut out, method);
            push32(&mut out, 0); // time, date
            push32(&mut out, 0); // crc32 (not checked by the reader)
            push32(&mut out, stored.len() as u32);
            push32(&mut out, data.len() as u32);
            push16(&mut out, name.len() as u16);
            push16(&mut out, 0);
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(&stored);

            push32(&mut central, CENTRAL_SIG);
            push16(&mut central, 20);
            push16(&mut central, 20);
            push16(&mut central, 0);
            push16(&mut central, method);
            push32(&mut central, 0);
            push32(&mut central, 0);
            push32(&mut central, stored.len() as u32);
            push32(&mut central, data.len() as u32);
            push16(&mut central, name.len() as u16);
            push16(&mut central, 0);
            push16(&mut central, 0);
            push16(&mut central, 0);
            push16(&mut central, 0);
            push32(&mut central, 0);
            push32(&mut central, offset);
            central.extend_from_slice(name.as_bytes());
        }
        let cd_offset = out.len() as u32;
        out.extend_from_slice(&central);
        push32(&mut out, EOCD_SIG);
        push32(&mut out, 0);
        push16(&mut out, entries.len() as u16);
        push16(&mut out, entries.len() as u16);
        push32(&mut out, central.len() as u32);
        push32(&mut out, cd_offset);
        push16(&mut out, comment.len() as u16);
        out.extend_from_slice(comment);
        out
    }

    fn prefixed(data: &[u8]) -> Vec<u8> {
        let mut v = Vec::new();
        push32(&mut v, data.len() as u32);
        v.extend_from_slice(data);
        v
    }

    /// A v2 (`v3` false) or v3 signature scheme block's value: one signer
    /// for each list of certificates. The signatures are empty.
    pub fn scheme(signers: &[&[&[u8]]], v3: bool) -> Vec<u8> {
        let mut all = Vec::new();
        for certs in signers {
            let list: Vec<u8> = certs.iter().flat_map(|c| prefixed(c)).collect();
            let mut signed = prefixed(b"digests");
            signed.extend(prefixed(&list));
            if v3 {
                push32(&mut signed, 24);
                push32(&mut signed, i32::MAX as u32);
            }
            signed.extend(prefixed(b""));
            let mut signer = prefixed(&signed);
            if v3 {
                push32(&mut signer, 24);
                push32(&mut signer, i32::MAX as u32);
            }
            signer.extend(prefixed(b""));
            signer.extend(prefixed(b"public key"));
            all.extend(prefixed(&signer));
        }
        prefixed(&all)
    }

    /// `zip` with an APK Signing Block of `(id, value)` pairs put before
    /// its central directory, as apksigner does.
    pub fn with_signing_block(zip: &[u8], pairs: &[(u32, &[u8])]) -> Vec<u8> {
        let eocd = zip.len() - EOCD_LEN;
        let cd_at = zip.u32_at(eocd + 16).unwrap() as usize;
        let mut body = Vec::new();
        for (id, value) in pairs {
            body.extend_from_slice(&(value.len() as u64 + 4).to_le_bytes());
            push32(&mut body, *id);
            body.extend_from_slice(value);
        }
        let size = body.len() as u64 + SIG_BLOCK_FOOTER_LEN;
        let mut out = zip[..cd_at].to_vec();
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&body);
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(SIG_BLOCK_MAGIC);
        let new_cd = out.len() as u32;
        out.extend_from_slice(&zip[cd_at..]);
        let eocd = out.len() - EOCD_LEN;
        out[eocd + 16..eocd + 20].copy_from_slice(&new_cd.to_le_bytes());
        out
    }

    /// A minimal APK declaring `package` that says `cert` signed it, with
    /// v2 and v3 signatures as today's APKs have.
    pub fn signed_apk(package: &str, cert: &[u8]) -> Vec<u8> {
        with_signing_block(
            &apk(package),
            &[
                (SIG_V2, &scheme(&[&[cert]], false)),
                (SIG_V3, &scheme(&[&[cert]], true)),
            ],
        )
    }

    /// A minimal split APK of `package`, the split `split`.
    pub fn split_apk(package: &str, split: &str) -> Vec<u8> {
        zip(
            &[(
                "AndroidManifest.xml",
                &manifest_xml_of("manifest", Some(package), Some(split), false),
                true,
            )],
            b"",
        )
    }

    /// A minimal APK declaring `package`.
    pub fn apk(package: &str) -> Vec<u8> {
        zip(
            &[
                (
                    "AndroidManifest.xml",
                    &manifest_xml("manifest", Some(package), false),
                    true,
                ),
                ("classes.dex", b"dex\n035\0", false),
            ],
            b"",
        )
    }
}

#[cfg(test)]
mod tests {
    use super::testutil::*;
    use super::*;

    fn pkg_of(bytes: &[u8]) -> Result<String, ApkError> {
        package_name_from(&bytes)
    }

    #[test]
    fn reads_package_from_utf16_and_utf8_manifests() {
        for (utf8, deflate) in [(false, true), (true, false), (true, true), (false, false)] {
            let xml = manifest_xml("manifest", Some("org.example.app"), utf8);
            let apk = zip(&[("AndroidManifest.xml", &xml, deflate)], b"");
            assert_eq!(pkg_of(&apk).unwrap(), "org.example.app", "utf8={utf8}");
        }
    }

    #[test]
    fn reads_long_strings_with_two_unit_lengths() {
        let long = format!("org.{}", "a".repeat(200));
        for utf8 in [false, true] {
            let xml = manifest_xml("manifest", Some(&long), utf8);
            let apk = zip(&[("AndroidManifest.xml", &xml, true)], b"");
            assert_eq!(pkg_of(&apk).unwrap(), long);
        }
        // UTF-16 lengths above 0x7FFF units use the two-unit form.
        let huge = format!("org.{}", "b".repeat(0x8100));
        let xml = manifest_xml("manifest", Some(&huge), false);
        let apk = zip(&[("AndroidManifest.xml", &xml, true)], b"");
        assert_eq!(pkg_of(&apk).unwrap(), huge);
    }

    #[test]
    fn finds_the_manifest_among_other_entries_and_behind_a_comment() {
        let xml = manifest_xml("manifest", Some("org.example.app"), false);
        // The comment contains a fake end-of-central-directory signature.
        let mut comment = EOCD_SIG.to_le_bytes().to_vec();
        comment.extend_from_slice(&[0xAA; 30]);
        let apk = zip(
            &[
                ("res/raw/a.bin", &[1, 2, 3], false),
                ("AndroidManifest.xml", &xml, true),
                ("classes.dex", b"dex", true),
            ],
            &comment,
        );
        assert_eq!(pkg_of(&apk).unwrap(), "org.example.app");
    }

    #[test]
    fn follows_zip64_end_records() {
        let plain = apk("org.example.big");
        // Split off the 22-byte EOCD and replace it with zip64 records.
        let eocd_at = plain.len() - EOCD_LEN;
        let (body, eocd) = plain.split_at(eocd_at);
        let (cd_size, cd_offset) = (eocd.u32_at(12).unwrap(), eocd.u32_at(16).unwrap());
        let mut out = body.to_vec();
        let rec_at = out.len() as u64;
        out.extend_from_slice(&EOCD64_SIG.to_le_bytes());
        out.extend_from_slice(&44u64.to_le_bytes());
        out.extend_from_slice(&[0; 4]); // versions
        out.extend_from_slice(&[0; 8]); // disks
        out.extend_from_slice(&2u64.to_le_bytes());
        out.extend_from_slice(&2u64.to_le_bytes());
        out.extend_from_slice(&u64::from(cd_size).to_le_bytes());
        out.extend_from_slice(&u64::from(cd_offset).to_le_bytes());
        out.extend_from_slice(&EOCD64_LOCATOR_SIG.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&rec_at.to_le_bytes());
        out.extend_from_slice(&1u32.to_le_bytes());
        out.extend_from_slice(&EOCD_SIG.to_le_bytes());
        out.extend_from_slice(&[0; 4]);
        out.extend_from_slice(&[0xFF; 4]); // entries
        out.extend_from_slice(&[0xFF; 8]); // size, offset
        out.extend_from_slice(&[0; 2]);
        assert_eq!(pkg_of(&out).unwrap(), "org.example.big");
    }

    #[test]
    fn zip64_extra_field_replaces_only_saturated_fields() {
        let mut entry = Entry {
            flags: 0,
            method: 8,
            compressed: 10,
            uncompressed: SATURATED32.into(),
            local_offset: SATURATED32.into(),
        };
        let mut extra = Vec::new();
        // An unrelated field first (zipalign padding uses 0xD935).
        extra.extend_from_slice(&0xD935u16.to_le_bytes());
        extra.extend_from_slice(&2u16.to_le_bytes());
        extra.extend_from_slice(&[0, 0]);
        extra.extend_from_slice(&ZIP64_EXTRA.to_le_bytes());
        extra.extend_from_slice(&16u16.to_le_bytes());
        extra.extend_from_slice(&0x1_0000_0000u64.to_le_bytes());
        extra.extend_from_slice(&0x2_0000_0000u64.to_le_bytes());
        apply_zip64_extra(&mut entry, &extra);
        assert_eq!(entry.uncompressed, 0x1_0000_0000);
        assert_eq!(entry.compressed, 10);
        assert_eq!(entry.local_offset, 0x2_0000_0000);
    }

    #[test]
    fn rejects_files_that_are_not_apks() {
        let cases: Vec<(&str, Vec<u8>)> = vec![
            ("text", b"just some text, not a zip".to_vec()),
            ("empty", Vec::new()),
            (
                "zip without manifest",
                zip(&[("classes.dex", b"dex", false)], b""),
            ),
            (
                "text manifest",
                zip(&[("AndroidManifest.xml", b"<manifest/>", true)], b""),
            ),
            (
                "wrong root",
                zip(
                    &[(
                        "AndroidManifest.xml",
                        &manifest_xml("application", Some("a.b"), false),
                        true,
                    )],
                    b"",
                ),
            ),
            (
                "no package attribute",
                zip(
                    &[(
                        "AndroidManifest.xml",
                        &manifest_xml("manifest", None, true),
                        true,
                    )],
                    b"",
                ),
            ),
        ];
        for (what, bytes) in cases {
            match pkg_of(&bytes) {
                Err(ApkError::Invalid(_)) => {}
                other => panic!("{what}: expected Invalid, got {other:?}"),
            }
        }
    }

    #[test]
    fn never_panics_on_truncated_or_corrupted_input() {
        let apk = apk("org.example.app");
        for len in 0..apk.len() {
            let _ = pkg_of(&apk[..len]);
        }
        for i in 0..apk.len() {
            for flip in [0xFF, 0x80, 0x01] {
                let mut bad = apk.clone();
                bad[i] ^= flip;
                let _ = pkg_of(&bad);
            }
        }
        let xml = manifest_xml("manifest", Some("org.example.app"), true);
        for len in 0..xml.len() {
            let _ = manifest_package(&xml[..len]);
        }
        for i in 0..xml.len() {
            let mut bad = xml.clone();
            bad[i] ^= 0xFF;
            let _ = manifest_package(&bad);
        }
    }

    fn certs_of(bytes: &[u8]) -> Result<Vec<Vec<u8>>, ApkError> {
        signing_certificates_from(&bytes)
    }

    fn refused(bytes: &[u8], why: &str) {
        let err = certs_of(bytes).unwrap_err().to_string();
        assert!(err.contains(why), "{err:?} should contain {why:?}");
    }

    #[test]
    fn reads_every_signers_certificates_from_v2_and_v3() {
        let signed = signed_apk("org.example.app", b"cert A");
        assert_eq!(certs_of(&signed).unwrap(), [b"cert A", b"cert A"]);
        // The package is still read: the block moved the central directory.
        assert_eq!(pkg_of(&signed).unwrap(), "org.example.app");

        // Two signers, a chain, other pairs around, and v3.1.
        let v2 = scheme(&[&[b"one", b"chain"], &[b"two"]], false);
        let v31 = scheme(&[&[b"three"]], true);
        let padded = with_signing_block(
            &apk("org.example.app"),
            &[
                (0x4272_6577, &[0; 100]),
                (SIG_V2, &v2),
                (SIG_V31, &v31),
                (0x6dff_800d, b"stamp"),
            ],
        );
        let certs = certs_of(&padded).unwrap();
        assert_eq!(certs, [&b"one"[..], b"chain", b"two", b"three"]);
    }

    #[test]
    fn an_apk_without_a_v2_or_v3_signature_is_an_error() {
        refused(&apk("org.example.app"), "no APK signing block");
        let other = with_signing_block(&apk("org.example.app"), &[(0x4272_6577, &[0; 8])]);
        refused(&other, "no v2 or v3 signature");
        let empty = with_signing_block(&apk("org.example.app"), &[(SIG_V2, &scheme(&[], false))]);
        refused(&empty, "without a signer");
        let no_cert =
            with_signing_block(&apk("org.example.app"), &[(SIG_V2, &scheme(&[&[]], false))]);
        refused(&no_cert, "without a certificate");
    }

    #[test]
    fn the_signing_block_is_found_only_where_android_looks() {
        let signed = signed_apk("org.example.app", b"cert A");
        let eocd = signed.len() - EOCD_LEN;

        // A zip64 locator before the end record: Android reads no v2 there.
        let mut zip64 = signed[..eocd].to_vec();
        zip64.extend_from_slice(&EOCD64_LOCATOR_SIG.to_le_bytes());
        zip64.extend_from_slice(&[0; EOCD64_LOCATOR_LEN - 4]);
        zip64.extend_from_slice(&signed[eocd..]);
        refused(&zip64, "zip64");

        // A central directory that doesn't end at the end record.
        let mut gap = signed.clone();
        let size = gap.u32_at(eocd + 12).unwrap() - 1;
        gap[eocd + 12..eocd + 16].copy_from_slice(&size.to_le_bytes());
        refused(&gap, "doesn't end at its end record");

        // The two sizes of the block differ.
        let cd_at = signed.u32_at(eocd + 16).unwrap() as usize;
        let mut sizes = signed.clone();
        sizes[cd_at - 24] ^= 1;
        refused(&sizes, "corrupt APK signing block");

        // A whole signed APK as another's zip comment: the end record
        // nearest the file's end counts, as for Android, and its central
        // directory isn't where it says, so neither signature is read.
        let mut commented = signed_apk("org.example.app", b"cert B");
        let at = commented.len() - 2;
        commented[at..].copy_from_slice(&(signed.len() as u16).to_le_bytes());
        commented.extend_from_slice(&signed);
        refused(&commented, "doesn't end at its end record");
    }

    #[test]
    fn signatures_never_panic_on_truncated_or_corrupted_input() {
        let signed = signed_apk("org.example.app", b"cert A");
        for cut in 0..signed.len() {
            let _ = certs_of(&signed[..cut]);
        }
        for i in 0..signed.len() {
            for flip in [0x01, 0x80, 0xFF] {
                let mut bad = signed.clone();
                bad[i] ^= flip;
                let _ = certs_of(&bad);
            }
        }
    }

    #[test]
    fn a_split_names_its_package_and_itself() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("base.apk");
        let split = dir.path().join("split.apk");
        std::fs::write(&base, apk("org.example.app")).unwrap();
        std::fs::write(&split, split_apk("org.example.app", "config.arm64_v8a")).unwrap();
        assert_eq!(identity(&base).unwrap(), ("org.example.app".into(), None));
        assert_eq!(
            identity(&split).unwrap(),
            ("org.example.app".into(), Some("config.arm64_v8a".into()))
        );
        assert!(identity(dir.path()).is_err());
    }

    fn unpacked(archive: &[u8], member: &Member) -> Result<Vec<u8>, ApkError> {
        let mut out = Vec::new();
        extract_from(&archive, member, &mut out).map(|()| out)
    }

    #[test]
    fn members_unpack_stored_and_deflated_across_chunks() {
        // Larger than a chunk both ways, and not all the same byte.
        let big: Vec<u8> = (0..3 * CHUNK + 17).map(|i| (i * 7 % 251) as u8).collect();
        let archive = zip(
            &[
                ("a/stored.bin", &big, false),
                ("deflated.bin", &big, true),
                ("empty", b"", false),
            ],
            b"comment",
        );
        let all = members_from(&&archive[..], 10).unwrap();
        let names: Vec<_> = all.iter().map(|m| m.name.as_slice()).collect();
        assert_eq!(names, [&b"a/stored.bin"[..], b"deflated.bin", b"empty"]);
        assert_eq!(all[0].size, big.len() as u64);
        assert_eq!(unpacked(&archive, &all[0]).unwrap(), big);
        assert_eq!(unpacked(&archive, &all[1]).unwrap(), big);
        assert_eq!(unpacked(&archive, &all[2]).unwrap(), b"");
        assert!(matches!(
            members_from(&&archive[..], 2),
            Err(ApkError::Invalid(why)) if why.contains("too many")
        ));
    }

    #[test]
    fn a_member_that_isnt_the_size_it_says_is_refused() {
        let data = vec![7u8; 4096];
        let archive = zip(&[("x", &data, true)], b"");
        let honest = members_from(&&archive[..], 10).unwrap().remove(0);
        // A zip bomb: more comes out than the directory says.
        let mut small = honest.clone();
        small.entry.uncompressed = 100;
        assert!(unpacked(&archive, &small).is_err());
        let mut large = honest.clone();
        large.entry.uncompressed = 5000;
        assert!(unpacked(&archive, &large).is_err());
        // Cut short, garbage, encrypted, another method.
        let mut short = honest.clone();
        short.entry.compressed -= 4;
        assert!(unpacked(&archive, &short).is_err());
        let garbage = zip(&[("x", &[0xFFu8; 64], false)], b"");
        let mut lying = members_from(&&garbage[..], 10).unwrap().remove(0);
        lying.entry.method = 8;
        assert!(unpacked(&garbage, &lying).is_err());
        let mut encrypted = honest.clone();
        encrypted.entry.flags = 1;
        assert!(unpacked(&archive, &encrypted).is_err());
        let mut other = honest.clone();
        other.entry.method = 12;
        assert!(unpacked(&archive, &other).is_err());
        assert_eq!(unpacked(&archive, &honest).unwrap(), data);
    }

    #[test]
    fn extract_writes_a_new_file_and_never_over_one() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bundle.zip");
        std::fs::write(&path, zip(&[("in/side.txt", b"hello", true)], b"")).unwrap();
        let member = members(&path, 10).unwrap().remove(0);
        let to = dir.path().join("out");
        extract(&path, &member, &to).unwrap();
        assert_eq!(std::fs::read(&to).unwrap(), b"hello");
        assert!(matches!(extract(&path, &member, &to), Err(ApkError::Io(_))));
    }

    #[test]
    fn reads_from_files_and_reports_unusable_paths() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("my app.apk");
        std::fs::write(&path, apk("org.example.app")).unwrap();
        assert_eq!(package_name(&path).unwrap(), "org.example.app");

        let truncated = dir.path().join("cut.apk");
        std::fs::write(&truncated, &apk("org.example.app")[..40]).unwrap();
        assert!(matches!(
            package_name(&truncated),
            Err(ApkError::Invalid(_))
        ));
        assert!(matches!(
            package_name(&dir.path().join("missing.apk")),
            Err(ApkError::Io(_))
        ));
        assert!(matches!(package_name(dir.path()), Err(ApkError::NotAFile)));
    }
}
