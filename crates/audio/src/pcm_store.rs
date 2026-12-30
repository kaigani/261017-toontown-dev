//! The per-user cache of decoded sound (design note 1 §3 item 4; H-2): `<cache>/pcm/<sha256>.ttpcm`, a 64-byte header
//! (magic, version, channels, rate, frames, flags, the source bytes' SHA-256) and f32 little-endian frames; the
//! sound's peaks beside it as `<sha256>.ttpk` (design note 1 §4: the per-user cache keeps them, so a project whose
//! package has no peak entry still draws at once). Read with plain
//! seek-and-read calls (no memory map, so no `unsafe`) through one block cache of 64 KiB blocks bounded at 64 MiB
//! (least recently used out first; the bound is never passed). The folder is bounded at 4 GiB (H-2), oldest first,
//! never a sound of the open project. A missing or damaged file is rebuilt from the package's bytes.

use std::collections::{BTreeSet, HashMap};
use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use crate::decode::{DecodeError, Sink, Stream};
use crate::source::Source;

/// The header's length.
pub const HEADER: u64 = 64;
/// The file's magic and version.
const MAGIC: &[u8; 8] = b"TTPCM\0\0\x01";
/// One block of the block cache.
pub const BLOCK: u64 = 64 * 1024;
/// The block cache's bound.
pub const BLOCK_CACHE_BYTES: u64 = 64 << 20;
/// The folder's bound (H-2).
pub const FOLDER_BYTES: u64 = 4 << 30;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    match m.lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    }
}

/// The block cache shared by every open cache file.
#[derive(Debug)]
pub struct BlockCache {
    bound: u64,
    inner: Mutex<Blocks>,
}

/// A cached block by (file, block index), with its last use.
type BlockMap = HashMap<(u64, u64), (Arc<Vec<u8>>, u64)>;

#[derive(Debug, Default)]
struct Blocks {
    map: BlockMap,
    bytes: u64,
    clock: u64,
}

impl BlockCache {
    /// A cache holding at most `bound` bytes.
    #[must_use]
    pub fn new(bound: u64) -> Self {
        Self { bound, inner: Mutex::new(Blocks::default()) }
    }

    /// Bytes held.
    #[must_use]
    pub fn bytes(&self) -> u64 {
        lock(&self.inner).bytes
    }

    fn get(&self, key: (u64, u64)) -> Option<Arc<Vec<u8>>> {
        let mut g = lock(&self.inner);
        g.clock += 1;
        let now = g.clock;
        g.map.get_mut(&key).map(|(b, stamp)| {
            *stamp = now;
            b.clone()
        })
    }

    fn put(&self, key: (u64, u64), block: Arc<Vec<u8>>) {
        let size = block.len() as u64;
        if size > self.bound {
            return;
        }
        let mut g = lock(&self.inner);
        while g.bytes + size > self.bound {
            let Some(oldest) = g.map.iter().min_by_key(|(_, (_, s))| *s).map(|(k, _)| *k) else { break };
            if let Some((b, _)) = g.map.remove(&oldest) {
                g.bytes -= b.len() as u64;
            }
        }
        g.clock += 1;
        let now = g.clock;
        if let Some((old, _)) = g.map.insert(key, (block, now)) {
            g.bytes -= old.len() as u64;
        }
        g.bytes += size;
    }
}

/// The cache folder.
#[derive(Debug, Clone)]
pub struct PcmCache {
    dir: PathBuf,
    blocks: Arc<BlockCache>,
    /// The sounds the folder's bound never removes (the open project's, and each one just written), shared by clones.
    kept: Arc<Mutex<BTreeSet<String>>>,
    /// The folder's bound in bytes, shared by clones: [`FOLDER_BYTES`] unless a test sets a smaller one.
    bound: Arc<AtomicU64>,
}

static NEXT_FILE: AtomicU64 = AtomicU64::new(1);

impl PcmCache {
    /// The cache in `dir` (created when the first file is written).
    #[must_use]
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            blocks: Arc::new(BlockCache::new(BLOCK_CACHE_BYTES)),
            kept: Arc::new(Mutex::new(BTreeSet::new())),
            bound: Arc::new(AtomicU64::new(FOLDER_BYTES)),
        }
    }

    /// From now on the folder's bound keeps exactly these sounds (a project was opened: its sounds).
    pub fn keep_only(&self, sha256s: BTreeSet<String>) {
        *lock(&self.kept) = sha256s;
    }

    /// The folder's bound also keeps this sound (one just written, or imported into the open project).
    pub fn keep(&self, sha256: &str) {
        lock(&self.kept).insert(sha256.to_owned());
    }

    /// Applies the folder's bound (H-2: 4 GiB): the least recently used files go first, never a kept sound. Called after
    /// each cache write and when a project opens (C81A-R1S-03). Answers the bytes removed.
    pub fn bound_folder(&self) -> u64 {
        let kept = lock(&self.kept).clone();
        self.prune(&kept, self.bound.load(Ordering::Relaxed))
    }

    /// Sets the folder's bound of this cache and its clones (a test of the bound with small files).
    #[cfg(feature = "test-hooks")]
    pub fn set_bound(&self, bytes: u64) {
        self.bound.store(bytes, Ordering::Relaxed);
    }

    /// The folder.
    #[must_use]
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The block cache (its size is reported by the memory check).
    #[must_use]
    pub fn blocks(&self) -> &Arc<BlockCache> {
        &self.blocks
    }

    fn path(&self, sha256: &str) -> PathBuf {
        self.dir.join(format!("{sha256}.ttpcm"))
    }

    /// The cached decode of the source with this SHA-256; `None` when there is none or it is damaged.
    #[must_use]
    pub fn open(&self, sha256: &str) -> Option<Arc<CachedPcm>> {
        let (file, Header { channels, rate, frames, repaired }) = checked_file(&self.path(sha256), &hex(sha256)?)?;
        // Touch the file so the folder's bound removes the least recently used first.
        let _ = file.set_modified(std::time::SystemTime::now());
        Some(Arc::new(CachedPcm {
            file: Mutex::new(file),
            key: NEXT_FILE.fetch_add(1, Ordering::Relaxed),
            channels,
            rate,
            frames,
            repaired,
            blocks: self.blocks.clone(),
        }))
    }

    /// A writer for the decode of the source with this SHA-256 (a decode [`Sink`]); finished by
    /// [`PcmWriter::finish`].
    ///
    /// # Errors
    /// The folder or the file cannot be created.
    pub fn writer(&self, sha256: &str) -> std::io::Result<PcmWriter> {
        std::fs::create_dir_all(&self.dir)?;
        let (tmp, file) = create_temp(&self.dir, sha256)?;
        let file = BufWriter::with_capacity(1 << 20, file);
        Ok(PcmWriter {
            file: Some(file),
            tmp,
            path: self.path(sha256),
            sha: hex(sha256).unwrap_or_default(),
            channels: 0,
            rate: 0,
            frames: 0,
            repaired: false,
        })
    }

    fn peaks_path(&self, sha256: &str) -> PathBuf {
        self.dir.join(format!("{sha256}.ttpk"))
    }

    /// The peaks kept beside the decode; `None` when there are none or they are of another source.
    #[must_use]
    pub fn peaks(&self, sha256: &str) -> Option<crate::peaks::Peaks> {
        let bytes = std::fs::read(self.peaks_path(sha256)).ok()?;
        crate::peaks::Peaks::from_bytes(&bytes, sha256)
    }

    /// Keeps the peaks beside the decode (written whole, then moved into place).
    ///
    /// # Errors
    /// The file cannot be written.
    pub fn put_peaks(&self, sha256: &str, peaks: &crate::peaks::Peaks) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        let (tmp, mut file) = create_temp(&self.dir, &format!("{sha256}.pk"))?;
        let written = file.write_all(&peaks.to_bytes(sha256)).and_then(|()| file.sync_all());
        drop(file);
        if let Err(e) = written {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        let path = self.peaks_path(sha256);
        install(&tmp, &path, || {
            std::fs::read(&path).ok().and_then(|b| crate::peaks::Peaks::from_bytes(&b, sha256)).is_some()
        })
    }

    /// Removes the oldest files until the folder holds at most `bound` bytes, never one whose SHA-256 is in `keep`.
    /// Answers the bytes removed.
    pub fn prune(&self, keep: &BTreeSet<String>, bound: u64) -> u64 {
        let Ok(dir) = std::fs::read_dir(&self.dir) else { return 0 };
        let mut files: Vec<(std::time::SystemTime, u64, PathBuf, String)> = dir
            .filter_map(Result::ok)
            .filter_map(|e| {
                let path = e.path();
                let name = path.file_name()?.to_str()?.to_owned();
                let sha = name.strip_suffix(".ttpcm").or_else(|| name.strip_suffix(".ttpk"))?.to_owned();
                let meta = e.metadata().ok()?;
                Some((meta.modified().ok()?, meta.len(), path, sha))
            })
            .collect();
        let mut total: u64 = files.iter().map(|f| f.1).sum();
        files.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.2.cmp(&b.2)));
        let mut removed = 0;
        for (_, len, path, sha) in files {
            if total <= bound {
                break;
            }
            if keep.contains(&sha) {
                continue;
            }
            if std::fs::remove_file(&path).is_ok() {
                total -= len;
                removed += len;
            }
        }
        removed
    }
}

/// What a cache file's header says.
struct Header {
    channels: u16,
    rate: u32,
    frames: u64,
    repaired: bool,
}

/// The cache file at `path` opened and checked: the magic, the source's SHA-256 (`sha`, 32 bytes), a channel count of
/// 1 or 2, a frame count above 0 and a length that holds exactly those frames.
fn checked_file(path: &Path, sha: &[u8]) -> Option<(File, Header)> {
    let mut file = File::open(path).ok()?;
    let mut head = [0_u8; HEADER as usize];
    file.read_exact(&mut head).ok()?;
    if head.get(..8)? != MAGIC || head.get(32..64)? != sha {
        return None;
    }
    let word = |a: usize| head.get(a..a + 4).and_then(|b| b.try_into().ok()).map(u32::from_le_bytes);
    let channels = u16::try_from(word(8)?).ok().filter(|c| (1..=2).contains(c))?;
    let rate = word(12)?;
    let frames = u64::from_le_bytes(head.get(16..24)?.try_into().ok()?);
    let repaired = head.get(24).is_some_and(|f| f & 1 != 0);
    let len = file.metadata().ok()?.len();
    if frames == 0 || len != HEADER + frames.checked_mul(u64::from(channels) * 4)? {
        return None;
    }
    Some((file, Header { channels, rate, frames, repaired }))
}

/// A new temporary file of this process in `dir`, named `<stem>.<process id>.<counter>.tmp` and created exclusively, so
/// two processes or two writers never share one (C81A-R1S-02).
fn create_temp(dir: &Path, stem: &str) -> std::io::Result<(PathBuf, File)> {
    let pid = std::process::id();
    let mut tries = 0;
    loop {
        let tmp = dir.join(format!("{stem}.{pid}.{}.tmp", NEXT_FILE.fetch_add(1, Ordering::Relaxed)));
        match OpenOptions::new().read(true).write(true).create_new(true).open(&tmp) {
            Ok(file) => return Ok((tmp, file)),
            // A file of an earlier process that had this id: take the next name.
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && tries < 64 => tries += 1,
            Err(e) => return Err(e),
        }
    }
}

/// Moves a finished temporary file into place. When the move fails but the file in place verifies (another process
/// installed the same sound first, and it is open or being replaced), the work is done: the temporary file goes and the
/// install succeeds.
fn install(tmp: &Path, path: &Path, verifies: impl Fn() -> bool) -> std::io::Result<()> {
    match std::fs::rename(tmp, path) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = std::fs::remove_file(tmp);
            if verifies() { Ok(()) } else { Err(e) }
        }
    }
}

/// Lower-case hex to 32 bytes.
fn hex(sha256: &str) -> Option<Vec<u8>> {
    if sha256.len() != 64 {
        return None;
    }
    (0..32).map(|i| u8::from_str_radix(sha256.get(2 * i..2 * i + 2)?, 16).ok()).collect()
}

/// Writes one cache file as the decode runs.
#[derive(Debug)]
pub struct PcmWriter {
    file: Option<BufWriter<File>>,
    tmp: PathBuf,
    path: PathBuf,
    sha: Vec<u8>,
    channels: u16,
    rate: u32,
    frames: u64,
    repaired: bool,
}

impl PcmWriter {
    /// Records that non-finite samples were replaced (kept in the header's flags, so a later import of the same bytes
    /// warns alike).
    pub fn set_repaired(&mut self, repaired: bool) {
        self.repaired = repaired;
    }

    fn io(e: &std::io::Error) -> DecodeError {
        DecodeError::Failed(format!("the decoded sound could not be cached: {e}"))
    }

    fn header(&self) -> [u8; HEADER as usize] {
        let mut h = [0_u8; HEADER as usize];
        h[..8].copy_from_slice(MAGIC);
        h[8..12].copy_from_slice(&u32::from(self.channels).to_le_bytes());
        h[12..16].copy_from_slice(&self.rate.to_le_bytes());
        h[16..24].copy_from_slice(&self.frames.to_le_bytes());
        h[24] = u8::from(self.repaired);
        for (d, s) in h[32..64].iter_mut().zip(&self.sha) {
            *d = *s;
        }
        h
    }

    /// Completes the file and moves it into place.
    ///
    /// # Errors
    /// The file cannot be written or renamed.
    pub fn finish(mut self) -> std::io::Result<()> {
        let Some(buf) = self.file.take() else { return Ok(()) };
        let mut file = buf.into_inner().map_err(std::io::IntoInnerError::into_error)?;
        file.seek(SeekFrom::Start(0))?;
        file.write_all(&self.header())?;
        file.sync_all()?;
        drop(file);
        install(&self.tmp, &self.path, || checked_file(&self.path, &self.sha).is_some())
    }
}

impl Drop for PcmWriter {
    fn drop(&mut self) {
        // Not finished (a refused or cancelled decode): the temporary file goes.
        if self.file.take().is_some() {
            let _ = std::fs::remove_file(&self.tmp);
        }
    }
}

impl Sink for PcmWriter {
    fn begin(&mut self, stream: &Stream) -> Result<(), DecodeError> {
        self.channels = stream.channels;
        self.rate = stream.rate;
        let h = self.header();
        match self.file.as_mut() {
            Some(f) => f.write_all(&h).map_err(|e| Self::io(&e)),
            None => Ok(()),
        }
    }

    fn frames(&mut self, interleaved: &[f32]) -> Result<(), DecodeError> {
        let Some(f) = self.file.as_mut() else { return Ok(()) };
        for s in interleaved {
            f.write_all(&s.to_le_bytes()).map_err(|e| Self::io(&e))?;
        }
        self.frames += (interleaved.len() / usize::from(self.channels.max(1))) as u64;
        Ok(())
    }
}

/// One open cache file, read through the block cache.
#[derive(Debug)]
pub struct CachedPcm {
    file: Mutex<File>,
    key: u64,
    channels: u16,
    rate: u32,
    frames: u64,
    repaired: bool,
    blocks: Arc<BlockCache>,
}

impl CachedPcm {
    /// Whether the decode replaced non-finite samples (`sound.sampleRepaired`).
    #[must_use]
    pub fn repaired(&self) -> bool {
        self.repaired
    }

    fn block(&self, index: u64) -> Option<Arc<Vec<u8>>> {
        if let Some(b) = self.blocks.get((self.key, index)) {
            return Some(b);
        }
        let total = HEADER + self.frames * u64::from(self.channels) * 4;
        let start = HEADER + index * BLOCK;
        if start >= total {
            return None;
        }
        let len = usize::try_from(BLOCK.min(total - start)).ok()?;
        let mut buf = vec![0_u8; len];
        {
            let mut f = lock(&self.file);
            f.seek(SeekFrom::Start(start)).ok()?;
            f.read_exact(&mut buf).ok()?;
        }
        let block = Arc::new(buf);
        self.blocks.put((self.key, index), block.clone());
        Some(block)
    }
}

impl Source for CachedPcm {
    fn channels(&self) -> u16 {
        self.channels
    }

    fn rate(&self) -> u32 {
        self.rate
    }

    fn frames(&self) -> u64 {
        self.frames
    }

    fn read(&self, from: i64, out: &mut [f32]) {
        out.fill(0.0);
        let c = u64::from(self.channels);
        let n = (out.len() as u64) / c;
        let first = from.max(0);
        let last = (from + n as i64).min(i64::try_from(self.frames).unwrap_or(i64::MAX));
        if last <= first {
            return;
        }
        // Sample offsets (not frames) relative to the data's start; `out` begins at sample `from × c`.
        let (s0, s1) = (first as u64 * c, last as u64 * c);
        let base = first - from;
        let mut current: Option<(u64, Arc<Vec<u8>>)> = None;
        for (k, s) in (s0..s1).enumerate() {
            let byte = s * 4;
            let bi = byte / BLOCK;
            if current.as_ref().is_none_or(|(i, _)| *i != bi) {
                match self.block(bi) {
                    Some(b) => current = Some((bi, b)),
                    None => return,
                }
            }
            let Some((_, block)) = &current else { return };
            let off = usize::try_from(byte - bi * BLOCK).unwrap_or(usize::MAX);
            let value = block.get(off..off + 4).and_then(|b| b.try_into().ok()).map_or(0.0, f32::from_le_bytes);
            let at = usize::try_from(base).unwrap_or(0) * c as usize + k;
            if let Some(slot) = out.get_mut(at) {
                *slot = value;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::Format;

    struct TempDir(PathBuf);

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn temp() -> TempDir {
        let p = std::env::temp_dir().join(format!(
            "tt-pcm-test-{}-{}",
            std::process::id(),
            NEXT_FILE.fetch_add(1, Ordering::Relaxed)
        ));
        TempDir(p)
    }

    #[test]
    fn a_cache_file_reads_back_what_was_written() {
        let dir = temp();
        let cache = PcmCache::new(dir.0.clone());
        let sha = "ab".repeat(32);
        let samples: Vec<f32> = (0..100_000).map(|i| (i as f32 * 0.001).sin()).collect();
        let mut w = cache.writer(&sha).unwrap();
        let stream = Stream { format: Format::Wav, file_channels: 2, channels: 2, rate: 44_100, bit_depth: Some(16) };
        w.begin(&stream).unwrap();
        w.frames(&samples).unwrap();
        w.finish().unwrap();
        let pcm = cache.open(&sha).unwrap();
        assert_eq!((pcm.channels(), pcm.rate(), pcm.frames()), (2, 44_100, 50_000));
        let mut out = vec![9.0; 2 * 300];
        pcm.read(-100, &mut out);
        assert!(out[..200].iter().all(|s| *s == 0.0));
        assert_eq!(&out[200..], &samples[..400]);
        let mut tail = vec![9.0; 2 * 10];
        pcm.read(49_995, &mut tail);
        assert_eq!(&tail[..10], &samples[99_990..]);
        assert!(tail[10..].iter().all(|s| *s == 0.0));
        assert!(cache.open(&"cd".repeat(32)).is_none());
    }

    #[test]
    fn the_block_cache_never_passes_its_bound() {
        let c = BlockCache::new(3 * 10);
        for i in 0..10 {
            c.put((1, i), Arc::new(vec![0; 10]));
            assert!(c.bytes() <= 30);
        }
        assert!(c.get((1, 9)).is_some() && c.get((1, 0)).is_none());
    }

    #[test]
    fn pruning_keeps_the_open_projects_sounds() {
        let dir = temp();
        std::fs::create_dir_all(&dir.0).unwrap();
        for (i, s) in ["aa", "bb", "cc"].iter().enumerate() {
            let p = dir.0.join(format!("{}.ttpcm", s.repeat(32)));
            std::fs::write(&p, vec![0; 100]).unwrap();
            let t = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000 + i as u64);
            File::options().write(true).open(&p).unwrap().set_modified(t).unwrap();
        }
        let cache = PcmCache::new(dir.0.clone());
        let keep: BTreeSet<String> = ["aa".repeat(32)].into_iter().collect();
        assert_eq!(cache.prune(&keep, 150), 200);
        assert!(dir.0.join(format!("{}.ttpcm", "aa".repeat(32))).exists());
        assert!(!dir.0.join(format!("{}.ttpcm", "bb".repeat(32))).exists());
    }
}
