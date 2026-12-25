//! The native BC store `<map>.bctex` beside the map, written by setup (`tools/asset_pipeline/map_bctex.py`): the disc
//! BC1 / BC3 levels of the map's DXT textures, rows bottom first. On the page binding array path those textures get BC
//! page classes built from these blobs (docs/hails-additions/49-lower-end-machines.md#native-pages-step-5-engine). A
//! missing, stale or damaged file means no store, and every texture is drawn from the `.skate` RGBA8 as before.

use bevy::render::render_resource::TextureFormat;
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

const MAGIC: &[u8; 4] = b"SKBC";
const VERSION: u32 = 1;
const BOTTOM_FIRST: u32 = 1;
const HEADER: usize = 64;
const ENTRY: usize = 40;
const ALIGN: u64 = 16;

/// One texture's blob in the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    pub format: TextureFormat,
    pub width: u32,
    pub height: u32,
    pub levels: u32,
    pub offset: u64,
    pub len: u64,
}

/// FNV-1a 64 of the `.skate` texture name, the store's index key.
pub(crate) fn name_hash(name: &str) -> u64 {
    name.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3))
}

fn format_of(code: u32) -> Option<(TextureFormat, u64)> {
    match code {
        1 => Some((TextureFormat::Bc1RgbaUnorm, 8)),
        3 => Some((TextureFormat::Bc3RgbaUnorm, 16)),
        _ => None,
    }
}

/// Byte length of each level, base first: whole 4x4 blocks down to one block.
pub(crate) fn level_lengths(block: u64, width: u32, height: u32, levels: u32) -> impl Iterator<Item = u64> {
    (0..levels).map(move |i| {
        let side = |s: u32| u64::from((s >> i).max(1).div_ceil(4));
        side(width) * side(height) * block
    })
}

impl Entry {
    /// The entry's levels, base first, out of its blob.
    #[cfg(test)]
    pub(crate) fn split<'a>(&self, blob: &'a [u8]) -> Vec<&'a [u8]> {
        let block = if self.format == TextureFormat::Bc1RgbaUnorm { 8 } else { 16 };
        let mut at = 0usize;
        level_lengths(block, self.width, self.height, self.levels)
            .map(|len| {
                let level = &blob[at..at + len as usize];
                at += len as usize;
                level
            })
            .collect()
    }
}

#[derive(Debug)]
pub(crate) struct NativeStore {
    path: PathBuf,
    file_len: u64,
    entries: HashMap<u64, Entry>,
    /// Entries left out: a hash two names share, or a base size wgpu cannot hold as BC.
    pub dropped: usize,
    /// Texture asset ids that stay RGBA8: the team brand textures (`<map>.teambrand`), whose swaps write RGBA8 layers.
    pub rgba8_ids: HashSet<u64>,
}

impl NativeStore {
    /// Reads the header and index; `skate_len` is the byte length of the `.skate` beside it.
    pub(crate) fn open(path: &Path, skate_len: u64) -> Result<Self, String> {
        let err = |e: std::io::Error| e.to_string();
        let mut file = std::fs::File::open(path).map_err(err)?;
        let file_len = file.metadata().map_err(err)?.len();
        let mut head = [0u8; HEADER];
        file.read_exact(&mut head).map_err(|_| "truncated header".to_owned())?;
        let u32_at = |b: &[u8], i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
        let u64_at = |b: &[u8], i: usize| u64::from_le_bytes(b[i..i + 8].try_into().unwrap());
        if &head[..4] != MAGIC || u32_at(&head, 4) != VERSION {
            return Err(format!("not a version {VERSION} store"));
        }
        if u32_at(&head, 12) & BOTTOM_FIRST == 0 {
            return Err("rows are not bottom first".into());
        }
        if u64_at(&head, 16) != skate_len {
            return Err(format!("written for a .skate of {} bytes, this one has {skate_len}", u64_at(&head, 16)));
        }
        let count = u32_at(&head, 8) as usize;
        if (HEADER + ENTRY * count) as u64 > file_len {
            return Err("truncated index".into());
        }
        let mut index = vec![0u8; ENTRY * count];
        file.read_exact(&mut index).map_err(err)?;
        let mut rows: Vec<(u64, Option<Entry>)> = Vec::with_capacity(count);
        let mut previous = None;
        for (i, raw) in index.chunks_exact(ENTRY).enumerate() {
            let hash = u64_at(raw, 0);
            let Some((format, block)) = format_of(u32_at(raw, 8)) else { return Err(format!("entry {i} has format {}", u32_at(raw, 8))) };
            let (width, height, levels) = (u32_at(raw, 12), u32_at(raw, 16), u32_at(raw, 20));
            let (offset, len) = (u64_at(raw, 24), u64_at(raw, 32));
            if width == 0 || height == 0 || levels == 0 || levels > 32 - width.max(height).leading_zeros() {
                return Err(format!("entry {i} has shape {width}x{height} with {levels} levels"));
            }
            if len != level_lengths(block, width, height, levels).sum::<u64>() || offset % ALIGN != 0
                || offset.checked_add(len).is_none_or(|end| end > file_len) || offset < (HEADER + ENTRY * count) as u64 {
                return Err(format!("entry {i} has a bad blob"));
            }
            if previous.is_some_and(|p| hash < p) {
                return Err("index is not sorted by name hash".into());
            }
            previous = Some(hash);
            let fits = width % 4 == 0 && height % 4 == 0;
            rows.push((hash, fits.then_some(Entry { format, width, height, levels, offset, len })));
        }
        let mut entries: HashMap<u64, Entry> = HashMap::with_capacity(count);
        let mut dropped = 0;
        for (i, &(hash, entry)) in rows.iter().enumerate() {
            let shared = rows.get(i.wrapping_sub(1)).is_some_and(|r| r.0 == hash) || rows.get(i + 1).is_some_and(|r| r.0 == hash);
            match entry.filter(|_| !shared) {
                Some(entry) => {
                    entries.insert(hash, entry);
                }
                None => dropped += 1,
            }
        }
        Ok(Self { path: path.to_owned(), file_len, entries, dropped, rgba8_ids: HashSet::new() })
    }

    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    pub(crate) fn entry(&self, name: &str) -> Option<Entry> {
        self.entries.get(&name_hash(name)).copied()
    }

    /// The blobs of `entries` (a table's hits) in one buffer, with each entry's offset moved to its place in it: the
    /// whole file in one read when they are most of it (the world table), else each blob alone (the backdrop's few),
    /// so a map load reads the store's bytes about once over all its tables.
    pub(crate) fn read_blobs(&self, entries: &mut [&mut Entry]) -> Result<Vec<u8>, String> {
        let wanted: u64 = entries.iter().map(|e| e.len).sum();
        if wanted * 2 > self.file_len {
            return self.read_all();
        }
        let mut file = std::fs::File::open(&self.path).map_err(|e| e.to_string())?;
        if file.metadata().map_err(|e| e.to_string())?.len() != self.file_len {
            return Err("the file changed since it was opened".into());
        }
        entries.sort_by_key(|e| e.offset);
        let mut bytes = vec![0u8; wanted as usize];
        let mut at = 0u64;
        for entry in entries.iter_mut() {
            file.seek(SeekFrom::Start(entry.offset)).map_err(|e| e.to_string())?;
            file.read_exact(&mut bytes[at as usize..(at + entry.len) as usize]).map_err(|e| e.to_string())?;
            entry.offset = at;
            at += entry.len;
        }
        Ok(bytes)
    }

    /// The whole file in one read; fails if the file changed since `open`.
    pub(crate) fn read_all(&self) -> Result<Vec<u8>, String> {
        let mut file = std::fs::File::open(&self.path).map_err(|e| e.to_string())?;
        if file.metadata().map_err(|e| e.to_string())?.len() != self.file_len {
            return Err("the file changed since it was opened".into());
        }
        file.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
        let mut bytes = Vec::with_capacity(self.file_len as usize);
        file.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        if bytes.len() as u64 != self.file_len {
            return Err("the file changed since it was opened".into());
        }
        Ok(bytes)
    }
}

pub(crate) fn path_for(map: &Path) -> PathBuf {
    map.with_extension("bctex")
}

fn registry() -> &'static Mutex<HashMap<String, Arc<NativeStore>>> {
    static STORES: OnceLock<Mutex<HashMap<String, Arc<NativeStore>>>> = OnceLock::new();
    STORES.get_or_init(Default::default)
}

/// Called where a map is read (beside `map_pages::register`): makes `<map>.bctex` the source of that map's BC pages
/// when it was written for this `.skate`. One log line says what was found.
pub(crate) fn register(name: &str, map_path: Option<&Path>) {
    let mut stores = registry().lock().unwrap_or_else(|e| e.into_inner());
    stores.remove(name);
    let Some(map_path) = map_path else { return };
    let path = path_for(map_path);
    if !path.is_file() {
        bevy::log::info!("NATIVE_STORE {name}: none ({} not found); pages stay RGBA8", path.display());
        return;
    }
    let opened = std::fs::metadata(map_path).map_err(|e| e.to_string()).and_then(|m| NativeStore::open(&path, m.len()));
    match opened {
        Ok(mut store) => {
            store.rgba8_ids = crate::team_brand::read_bindings(&map_path.with_extension("teambrand")).iter().map(|b| b.texture).collect();
            bevy::log::info!(
                "NATIVE_STORE {name}: {} entries ({} dropped, {} team brand ids stay RGBA8) from {}",
                store.len(),
                store.dropped,
                store.rgba8_ids.len(),
                path.display()
            );
            stores.insert(name.to_owned(), Arc::new(store));
        }
        Err(error) => bevy::log::warn!("NATIVE_STORE {name}: {} not used: {error}; pages stay RGBA8", path.display()),
    }
}

pub(crate) fn lookup(name: &str) -> Option<Arc<NativeStore>> {
    registry().lock().unwrap_or_else(|e| e.into_inner()).get(name).cloned()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Same layout as `map_bctex.write_store`: (name, format code, width, height, levels base first).
    pub(crate) fn write_store(path: &Path, textures: &[(&str, u32, u32, u32, Vec<Vec<u8>>)], skate_len: u64) {
        let align = |v: u64| v.div_ceil(ALIGN) * ALIGN;
        let mut rows: Vec<_> = textures.iter().collect();
        rows.sort_by_key(|t| (t.1, t.2, t.3, t.4.len(), t.0));
        let mut offset = align((HEADER + ENTRY * rows.len()) as u64);
        let mut index = Vec::new();
        for t in &rows {
            let len: u64 = t.4.iter().map(|l| l.len() as u64).sum();
            index.push((name_hash(t.0), t.1, t.2, t.3, t.4.len() as u32, offset, len));
            offset = align(offset + len);
        }
        index.sort();
        let mut out = Vec::new();
        out.extend_from_slice(MAGIC);
        for v in [VERSION, rows.len() as u32, BOTTOM_FIRST] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&skate_len.to_le_bytes());
        out.extend_from_slice(&[0x11; 32]);
        out.extend_from_slice(&0u64.to_le_bytes());
        for (hash, code, w, h, levels, offset, len) in index {
            out.extend_from_slice(&hash.to_le_bytes());
            for v in [code, w, h, levels] {
                out.extend_from_slice(&v.to_le_bytes());
            }
            out.extend_from_slice(&offset.to_le_bytes());
            out.extend_from_slice(&len.to_le_bytes());
        }
        for t in &rows {
            out.resize(align(out.len() as u64) as usize, 0);
            t.4.iter().for_each(|l| out.extend_from_slice(l));
        }
        std::fs::write(path, out).unwrap();
    }

    pub(crate) fn levels(code: u32, width: u32, height: u32, count: u32, seed: u8) -> Vec<Vec<u8>> {
        let block = if code == 1 { 8 } else { 16 };
        level_lengths(block, width, height, count)
            .enumerate()
            .map(|(i, len)| (0..len).map(|k| seed.wrapping_add(i as u8).wrapping_add(k as u8)).collect())
            .collect()
    }

    fn dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("skbc-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn reads_the_python_writers_fixture() {
        let path = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tools/asset_pipeline/testdata/map_bctex_v1.bctex"));
        assert_eq!(name_hash(""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(name_hash("a"), 0xaf63_dc4c_8601_ec8c);
        let store = NativeStore::open(path, 1234).unwrap();
        assert_eq!((store.len(), store.dropped), (3, 0));
        let bytes = store.read_all().unwrap();
        // test_map_bctex.py FIXTURE_TEXTURES: level i of texture n holds bytes (n * 31 + i * 7 + k) & 0xFF.
        let expected = [("0x0000000000000001", TextureFormat::Bc1RgbaUnorm, 8, 8, 4), ("0xabc", TextureFormat::Bc3RgbaUnorm, 4, 4, 1),
            ("tex_wide", TextureFormat::Bc1RgbaUnorm, 16, 4, 2)];
        for (n, (name, format, width, height, count)) in expected.into_iter().enumerate() {
            let entry = store.entry(name).unwrap();
            assert_eq!((entry.format, entry.width, entry.height, entry.levels), (format, width, height, count), "{name}");
            assert_eq!(entry.offset % 16, 0);
            let split = entry.split(&bytes[entry.offset as usize..][..entry.len as usize]);
            assert_eq!(split.len(), count as usize);
            for (i, level) in split.iter().enumerate() {
                assert!(level.iter().enumerate().all(|(k, &b)| b == ((n * 31 + i * 7 + k) & 0xFF) as u8), "{name} level {i}");
            }
        }
        assert_eq!(store.entry("0x0000000000000001").unwrap().split(&[0; 64]).iter().map(|l| l.len()).collect::<Vec<_>>(), [32, 8, 8, 8]);
        assert!(store.entry("missing").is_none());
        assert!(NativeStore::open(path, 1235).unwrap_err().contains("1234"), "a .skate of another length is stale");
    }

    #[test]
    fn damaged_files_are_refused_and_shared_hashes_or_odd_sizes_dropped() {
        let dir = dir("damaged");
        let path = dir.join("m.bctex");
        let textures = vec![("a", 1, 8, 8, levels(1, 8, 8, 4, 1)), ("b", 3, 4, 4, levels(3, 4, 4, 3, 2)), ("odd", 1, 6, 4, levels(1, 6, 4, 1, 3))];
        write_store(&path, &textures, 77);
        let store = NativeStore::open(&path, 77).unwrap();
        assert_eq!((store.len(), store.dropped), (2, 1), "a 6x4 BC texture cannot be a wgpu BC texture");
        let b = store.entry("b").unwrap();
        assert_eq!((b.format, b.levels, b.len), (TextureFormat::Bc3RgbaUnorm, 3, 48));
        let good = std::fs::read(&path).unwrap();
        let patch = |at: usize, bytes: &[u8]| {
            let mut data = good.clone();
            data[at..at + bytes.len()].copy_from_slice(bytes);
            std::fs::write(&path, data).unwrap();
            NativeStore::open(&path, 77).err().unwrap_or_default()
        };
        assert!(patch(0, b"SKPG").contains("version"));
        assert!(patch(4, &2u32.to_le_bytes()).contains("version"));
        assert!(patch(12, &0u32.to_le_bytes()).contains("bottom first"));
        assert!(patch(8, &1000u32.to_le_bytes()).contains("truncated"));
        assert!(patch(HEADER + 8, &2u32.to_le_bytes()).contains("format"));
        assert!(patch(HEADER + 32, &7u64.to_le_bytes()).contains("bad blob"));
        assert!(patch(HEADER + 24, &1u64.to_le_bytes()).contains("bad blob"));
        assert!(patch(HEADER + 20, &9u32.to_le_bytes()).contains("levels"));
        assert!(patch(HEADER, &u64::MAX.to_le_bytes()).contains("sorted"));
        std::fs::write(&path, &good[..good.len() - 1]).unwrap();
        assert!(NativeStore::open(&path, 77).unwrap_err().contains("bad blob"), "a cut blob");
        std::fs::write(&path, &good[..30]).unwrap();
        assert!(NativeStore::open(&path, 77).unwrap_err().contains("header"));

        // Two names with one hash: both are dropped (the setup writer refuses to write such a pair).
        let mut data = good.clone();
        let second = data[HEADER + ENTRY..HEADER + ENTRY + 8].to_vec();
        data[HEADER..HEADER + 8].copy_from_slice(&second);
        std::fs::write(&path, data).unwrap();
        let store = NativeStore::open(&path, 77).unwrap();
        assert_eq!(store.len() + store.dropped, 3);
        assert!(store.dropped >= 2);

        // A file replaced after `open` is not read.
        write_store(&path, &textures, 77);
        let store = NativeStore::open(&path, 77).unwrap();
        write_store(&path, &textures[..1], 77);
        assert!(store.read_all().is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_few_hits_read_only_their_blobs_and_most_hits_read_the_file_once() {
        let dir = dir("blobs");
        let path = dir.join("m.bctex");
        let textures = vec![("big", 1, 64, 64, levels(1, 64, 64, 7, 5)), ("a", 1, 8, 8, levels(1, 8, 8, 4, 1)), ("b", 3, 4, 4, levels(3, 4, 4, 3, 2))];
        write_store(&path, &textures, 1);
        let store = NativeStore::open(&path, 1).unwrap();
        let (mut a, mut b) = (store.entry("a").unwrap(), store.entry("b").unwrap());
        let bytes = store.read_blobs(&mut [&mut b, &mut a]).unwrap();
        assert_eq!(bytes.len() as u64, a.len + b.len, "only the two blobs");
        assert_eq!(bytes[a.offset as usize..][..a.len as usize], textures[1].4.concat());
        assert_eq!(bytes[b.offset as usize..][..b.len as usize], textures[2].4.concat());
        let original = store.entry("big").unwrap();
        let mut big = original;
        let bytes = store.read_blobs(&mut [&mut big]).unwrap();
        assert_eq!((bytes.len() as u64, big.offset), (std::fs::metadata(&path).unwrap().len(), original.offset), "the whole file, offsets kept");
        assert_eq!(bytes[big.offset as usize..][..big.len as usize], textures[0].4.concat());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn register_takes_only_a_store_for_this_skate_and_reads_the_team_brand_ids() {
        let dir = dir("register");
        let map = dir.join("Reg.skate");
        std::fs::write(&map, [0u8; 10]).unwrap();
        register("Reg", Some(&map));
        assert!(lookup("Reg").is_none(), "no store");
        write_store(&path_for(&map), &[("0x10", 1, 4, 4, levels(1, 4, 4, 3, 0))], 11);
        register("Reg", Some(&map));
        assert!(lookup("Reg").is_none(), "written for another .skate");
        write_store(&path_for(&map), &[("0x10", 1, 4, 4, levels(1, 4, 4, 3, 0))], 10);
        std::fs::write(map.with_extension("teambrand"), r#"{"bindings":[{"texture":"0x10","tier":"0x1"}]}"#).unwrap();
        register("Reg", Some(&map));
        let store = lookup("Reg").unwrap();
        assert_eq!(store.len(), 1);
        assert_eq!(store.rgba8_ids, HashSet::from([0x10]));
        register("Reg", None);
        assert!(lookup("Reg").is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
