//! World texture pages baked ahead of time (`<map>.pages` next to the `.skate`, written by `--bake-map-pages`; setup
//! does not run it yet, doc 25): the exact bytes `retail_render::Slab::upload_page` builds at load (layers plus their
//! mip chains), so a map loads them instead of rebuilding them. The bake runs without a render device, so it holds the
//! eight-binding path's pages; the binding array path's pages miss and are built at load. Plan:
//! .local/research/b1133-asset-addressing-and-storage.md phase 2.
//!
//! Layout (little endian): `SKPG`, version u32, the map fingerprint u64 (`config::map_fingerprint` of the `.skate`
//! the pages were built from), entry count u32, then per entry key u64, width u32, height u32, layers u32, levels
//! u32, offset u64, length u64, then the page bytes. A page file whose fingerprint differs from the loaded map is
//! ignored, and a page whose key is not in the file is built as before, so a stale or partial file never changes
//! what is drawn. `SKATE_MAP_PAGES=0` ignores every page file.

use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

const MAGIC: &[u8; 4] = b"SKPG";
const VERSION: u32 = 1;
const HEADER: u64 = 20;
const ENTRY: u64 = 40;

/// One page as `upload_page` hands it to the renderer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Page {
    pub key: u64,
    pub width: u32,
    pub height: u32,
    pub layers: u32,
    pub levels: u32,
    pub bytes: Vec<u8>,
}

pub(crate) const PLAIN: u32 = 0;
pub(crate) const MIPS: u32 = 1;
pub(crate) const CUBES: u32 = 2;

/// The identity of a page: its size, its kind, the build code ([`algorithm`]) and each layer's [`texture_signature`]
/// in order. The bytes are a function of exactly these, so a key that matches can only hold the same bytes.
pub(crate) fn key(width: u32, height: u32, kind: u32, layers: &[u64]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    let mut eat = |v: u64| {
        for b in v.to_le_bytes() {
            hash = (hash ^ u64::from(b)).wrapping_mul(0x100_0000_01b3);
        }
    };
    eat(algorithm());
    eat(u64::from(width));
    eat(u64::from(height));
    eat(u64::from(kind));
    eat(layers.len() as u64);
    layers.iter().copied().for_each(&mut eat);
    hash
}

/// A hash of the source the pages are built by: any edit to it makes every older page file miss.
fn algorithm() -> u64 {
    static HASH: OnceLock<u64> = OnceLock::new();
    *HASH.get_or_init(|| content_hash(include_str!("retail_render.rs").as_bytes()))
}

/// A source texture's identity for [`key`]: its slot, name, size and every pixel.
pub(crate) fn texture_signature(id: u32, texture: &skate_data::skate_map::Texture) -> u64 {
    let mut hash = content_hash(&texture.rgba);
    for v in [u64::from(id), u64::from(texture.width), u64::from(texture.height), content_hash(texture.name.as_bytes())] {
        hash = (hash ^ v).wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(29);
    }
    hash
}

fn content_hash(bytes: &[u8]) -> u64 {
    let mut hash = 0x243f_6a88_85a3_08d3u64 ^ bytes.len() as u64;
    let mut words = bytes.chunks_exact(8);
    for word in &mut words {
        hash = (hash ^ u64::from_le_bytes(word.try_into().unwrap())).wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(31);
    }
    for &b in words.remainder() {
        hash = (hash ^ u64::from(b)).wrapping_mul(0x100_0000_01b3);
    }
    hash
}

pub(crate) fn path_for(map: &Path) -> PathBuf {
    map.with_extension("pages")
}

pub(crate) fn write(path: &Path, fingerprint: u64, pages: &[Page]) -> Result<(), String> {
    let tmp = path.with_extension("pages.tmp");
    let result = (|| -> std::io::Result<()> {
        let mut file = std::io::BufWriter::new(std::fs::File::create(&tmp)?);
        file.write_all(MAGIC)?;
        file.write_all(&VERSION.to_le_bytes())?;
        file.write_all(&fingerprint.to_le_bytes())?;
        file.write_all(&(pages.len() as u32).to_le_bytes())?;
        let mut offset = HEADER + ENTRY * pages.len() as u64;
        for page in pages {
            file.write_all(&page.key.to_le_bytes())?;
            for v in [page.width, page.height, page.layers, page.levels] {
                file.write_all(&v.to_le_bytes())?;
            }
            file.write_all(&offset.to_le_bytes())?;
            file.write_all(&(page.bytes.len() as u64).to_le_bytes())?;
            offset += page.bytes.len() as u64;
        }
        for page in pages {
            file.write_all(&page.bytes)?;
        }
        file.into_inner().map_err(|e| e.into_error())?.sync_all()
    })();
    result
        .and_then(|()| std::fs::rename(&tmp, path))
        .map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            format!("{}: {e}", path.display())
        })
}

struct Entry {
    width: u32,
    height: u32,
    layers: u32,
    levels: u32,
    offset: u64,
    len: u64,
}

pub(crate) struct PageFile {
    path: PathBuf,
    pub fingerprint: u64,
    entries: HashMap<u64, Entry>,
}

impl PageFile {
    pub(crate) fn open(path: &Path) -> Result<Self, String> {
        let err = |e: std::io::Error| format!("{}: {e}", path.display());
        let mut file = std::fs::File::open(path).map_err(err)?;
        let size = file.metadata().map_err(err)?.len();
        let mut head = [0u8; HEADER as usize];
        file.read_exact(&mut head).map_err(err)?;
        if &head[..4] != MAGIC || u32::from_le_bytes(head[4..8].try_into().unwrap()) != VERSION {
            return Err(format!("{}: not a version {VERSION} page file", path.display()));
        }
        let fingerprint = u64::from_le_bytes(head[8..16].try_into().unwrap());
        let count = u32::from_le_bytes(head[16..20].try_into().unwrap()) as u64;
        let mut table = vec![0u8; (ENTRY * count) as usize];
        file.read_exact(&mut table).map_err(err)?;
        let mut entries = HashMap::new();
        for raw in table.chunks_exact(ENTRY as usize) {
            let u32_at = |i: usize| u32::from_le_bytes(raw[i..i + 4].try_into().unwrap());
            let u64_at = |i: usize| u64::from_le_bytes(raw[i..i + 8].try_into().unwrap());
            let entry = Entry { width: u32_at(8), height: u32_at(12), layers: u32_at(16), levels: u32_at(20), offset: u64_at(24), len: u64_at(32) };
            if entry.offset.checked_add(entry.len).is_none_or(|end| end > size) {
                return Err(format!("{}: a page runs past the end of the file", path.display()));
            }
            entries.insert(u64_at(0), entry);
        }
        Ok(Self { path: path.to_owned(), fingerprint, entries })
    }

    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    /// The page's (levels, bytes) when the file holds this key with the same shape.
    pub(crate) fn read(&self, key: u64, width: u32, height: u32, layers: u32) -> Option<(u32, Vec<u8>)> {
        let entry = self.entries.get(&key)?;
        if (entry.width, entry.height, entry.layers) != (width, height, layers) {
            return None;
        }
        let mut file = std::fs::File::open(&self.path).ok()?;
        file.seek(SeekFrom::Start(entry.offset)).ok()?;
        let mut bytes = vec![0u8; entry.len as usize];
        file.read_exact(&mut bytes).ok()?;
        HITS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Some((entry.levels, bytes))
    }
}

fn registry() -> &'static Mutex<HashMap<String, Arc<PageFile>>> {
    static FILES: OnceLock<Mutex<HashMap<String, Arc<PageFile>>>> = OnceLock::new();
    FILES.get_or_init(Default::default)
}

fn enabled() -> bool {
    std::env::var("SKATE_MAP_PAGES").map_or(true, |v| v != "0")
}

/// Called where a map is read with its fingerprint: makes the map's page file (if any, and if it was built from these
/// exact bytes) the source of that map's pages. Any earlier registration for the name is dropped first.
pub(crate) fn register(name: &str, map_path: Option<&Path>, fingerprint: u64) {
    let mut files = registry().lock().unwrap_or_else(|e| e.into_inner());
    files.remove(name);
    let Some(map_path) = map_path.filter(|_| enabled()) else { return };
    let path = path_for(map_path);
    if !path.is_file() {
        return;
    }
    match PageFile::open(&path) {
        Ok(file) if file.fingerprint == fingerprint => {
            bevy::log::info!("MAP_PAGES {name}: {} pages from {}", file.len(), path.display());
            files.insert(name.to_owned(), Arc::new(file));
        }
        Ok(_) => bevy::log::warn!("MAP_PAGES {name}: {} was built from other map bytes; building pages at load", path.display()),
        Err(error) => bevy::log::warn!("MAP_PAGES {name}: {error}; building pages at load"),
    }
}

pub(crate) static HITS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

#[cfg(test)]
pub(crate) fn install(name: &str, file: Option<PageFile>) {
    let mut files = registry().lock().unwrap_or_else(|e| e.into_inner());
    files.remove(name);
    if let Some(file) = file {
        files.insert(name.to_owned(), Arc::new(file));
    }
}

pub(crate) fn lookup(name: &str) -> Option<Arc<PageFile>> {
    registry().lock().unwrap_or_else(|e| e.into_inner()).get(name).cloned()
}

thread_local! {
    static RECORDER: std::cell::RefCell<Option<Vec<Page>>> = const { std::cell::RefCell::new(None) };
}

/// Setup only: collect every page the material table builds on this thread.
pub(crate) fn record<R>(job: impl FnOnce() -> R) -> (R, Vec<Page>) {
    RECORDER.with(|r| *r.borrow_mut() = Some(Vec::new()));
    let result = job();
    let pages = RECORDER.with(|r| r.borrow_mut().take()).unwrap_or_default();
    (result, pages)
}

pub(crate) fn recording() -> bool {
    RECORDER.with(|r| r.borrow().is_some())
}

pub(crate) fn push(page: Page) {
    RECORDER.with(|r| {
        if let Some(pages) = r.borrow_mut().as_mut() {
            pages.push(page);
        }
    });
}

struct Discard;

impl<A: bevy::asset::Asset> crate::map_render::AssetSink<A> for Discard {
    fn add(&mut self, _: A) -> bevy::asset::Handle<A> {
        bevy::asset::Handle::default()
    }
}

/// Builds the map's material table exactly as a load does and returns every page it built.
pub(crate) fn build_pages(map: &skate_data::skate_map::SkateMap, asset_root: &Path) -> Vec<Page> {
    let tuning = crate::retail_render::MaterialTuning::load(asset_root);
    let environment = crate::retail_render::RetailScene::for_map(map)
        .then(|| crate::retail_sky::SkyPackage::load(asset_root, &map.name).ok())
        .flatten()
        .map(|sky| sky.environment())
        .unwrap_or_default();
    record(|| {
        crate::retail_render::MaterialTable::build(map, &tuning, &environment, &mut Discard, &mut Discard, &mut Discard);
    })
    .1
}

/// Writes `<map>.pages` for one map; returns (pages, bytes).
pub(crate) fn bake(map_path: &Path, asset_root: &Path) -> Result<(usize, u64), String> {
    let map = skate_data::skate_map::SkateMap::load(map_path)?;
    let fingerprint = crate::config::map_fingerprint(Some(map_path))?;
    let pages = build_pages(&map, asset_root);
    write(&path_for(map_path), fingerprint, &pages)?;
    Ok((pages.len(), pages.iter().map(|p| p.bytes.len() as u64).sum()))
}

pub(crate) fn cli() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    if args.next()? != "--bake-map-pages" {
        return None;
    }
    let Some(root) = args.next().map(PathBuf::from) else {
        eprintln!("Usage: skate3rust --bake-map-pages <assets root> <map.skate>...");
        return Some(2);
    };
    let mut failed = 0;
    for map in args.map(PathBuf::from) {
        match bake(&map, &root) {
            Ok((count, bytes)) => println!("MAP_PAGES_READY {} pages={count} bytes={bytes}", map.display()),
            Err(error) => {
                eprintln!("MAP_PAGES_FAILED {}: {error}", map.display());
                let _ = std::fs::remove_file(path_for(&map));
                failed += 1;
            }
        }
    }
    Some(i32::from(failed > 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_round_trip_and_a_foreign_key_or_shape_reads_nothing() {
        let dir = std::env::temp_dir().join(format!("skpg-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("m.pages");
        let a = Page { key: key(4, 4, MIPS, &[1, 2]), width: 4, height: 4, layers: 2, levels: 3, bytes: (0..=200).collect() };
        let b = Page { key: key(8, 4, PLAIN, &[3]), width: 8, height: 4, layers: 1, levels: 1, bytes: vec![7; 128] };
        write(&path, 0xfeed, &[a.clone(), b.clone()]).unwrap();
        let file = PageFile::open(&path).unwrap();
        assert_eq!(file.fingerprint, 0xfeed);
        assert_eq!(file.read(a.key, 4, 4, 2), Some((3, a.bytes.clone())));
        assert_eq!(file.read(b.key, 8, 4, 1), Some((1, b.bytes.clone())));
        assert_eq!(file.read(a.key, 8, 4, 2), None, "same key, other shape");
        assert_eq!(file.read(key(4, 4, MIPS, &[2, 1]), 4, 4, 2), None, "layer order is part of the key");
        assert!(!path.with_extension("pages.tmp").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_page_file_for_other_map_bytes_is_not_used() {
        let dir = std::env::temp_dir().join(format!("skpg-reg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let map = dir.join("Reg.skate");
        write(&path_for(&map), 1, &[]).unwrap();
        register("Reg", Some(&map), 2);
        assert!(lookup("Reg").is_none());
        register("Reg", Some(&map), 1);
        assert!(lookup("Reg").is_some());
        register("Reg", None, 1);
        assert!(lookup("Reg").is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
