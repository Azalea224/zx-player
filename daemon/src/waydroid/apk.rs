//! Reads an APK's package name, so `InstallApk` knows which package to wait for
//! (docs/waydroid-integration.md §6.13).
//!
//! An APK is a zip archive. Its `AndroidManifest.xml` is Android binary XML: a
//! string pool followed by one chunk per XML node. The package name is the
//! un-namespaced `package` attribute of the root `<manifest>` element. Only what
//! that needs is parsed, and every offset is bounds-checked, so a malformed file
//! is an error and never a panic.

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
    // stat before open: opening a FIFO for reading would block.
    let meta = std::fs::metadata(path).map_err(ApkError::Io)?;
    if !meta.is_file() {
        return Err(ApkError::NotAFile);
    }
    let file = File::open(path).map_err(ApkError::Io)?;
    package_name_from(&FileSource {
        file,
        size: meta.len(),
    })
}

fn package_name_from(src: &dyn Source) -> Result<String, ApkError> {
    manifest_package(&read_entry(src, MANIFEST)?)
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

struct Entry {
    flags: u16,
    method: u16,
    compressed: u64,
    uncompressed: u64,
    local_offset: u64,
}

fn find_entry(src: &dyn Source, name: &[u8]) -> Result<Entry, ApkError> {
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
        if cd.get(name_at..extra_at) == Some(name) {
            let mut entry = Entry {
                flags: cd.u16_at(p + 8).or_invalid(corrupt)?,
                method: cd.u16_at(p + 10).or_invalid(corrupt)?,
                compressed: cd.u32_at(p + 20).or_invalid(corrupt)?.into(),
                uncompressed: cd.u32_at(p + 24).or_invalid(corrupt)?.into(),
                local_offset: cd.u32_at(p + 42).or_invalid(corrupt)?.into(),
            };
            let extra = cd.get(extra_at..extra_at + extra_len).or_invalid(corrupt)?;
            apply_zip64_extra(&mut entry, extra);
            return Ok(entry);
        }
        p = extra_at + extra_len + comment_len;
    }
    Err(invalid("no AndroidManifest.xml"))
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

fn read_entry(src: &dyn Source, name: &[u8]) -> Result<Vec<u8>, ApkError> {
    let entry = find_entry(src, name)?;
    if entry.flags & 1 != 0 {
        return Err(invalid("AndroidManifest.xml is encrypted"));
    }
    if entry.compressed > MAX_MANIFEST as u64 || entry.uncompressed > MAX_MANIFEST as u64 {
        return Err(invalid("AndroidManifest.xml is too large"));
    }
    let local = src.read_at(entry.local_offset, LOCAL_LEN)?;
    if local.u32_at(0) != Some(LOCAL_SIG) {
        return Err(invalid("corrupt zip local header"));
    }
    let name_len = local.u16_at(26).or_invalid("corrupt zip local header")?;
    let extra_len = local.u16_at(28).or_invalid("corrupt zip local header")?;
    let data_at =
        entry.local_offset + (LOCAL_LEN as u64) + u64::from(name_len) + u64::from(extra_len);
    let data = src.read_at(data_at, entry.compressed as usize)?;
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
                return root_package(&chunk[chunk_header..], pool);
            }
            _ => {}
        }
        p += chunk_len;
    }
    Err(invalid("AndroidManifest.xml has no root element"))
}

/// `ext` is the root element's `ResXMLTree_attrExt` followed by its attributes.
fn root_package(ext: &[u8], pool: &StringPool) -> Result<String, ApkError> {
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
        if ns != NO_INDEX || pool.get(name).as_deref() != Some("package") {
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
            .or_invalid("the manifest's package attribute is not a string");
    }
    Err(invalid("the manifest has no package attribute"))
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
        const URI: &str = "http://schemas.android.com/apk/res/android";
        let pkg = package.unwrap_or("");
        let strings = ["versionCode", "package", "android", URI, root, pkg];
        let (version_code, package_attr, prefix, uri, root_name, value) = (0, 1, 2, 3, 4, 5);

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
        let attrs = if package.is_some() { 2 } else { 1 };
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
