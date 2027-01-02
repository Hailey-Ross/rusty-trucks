//! Which Skate games the player has (skate., Skate 2, Skate 3; Xbox 360 or PlayStation 3), read from the games' own
//! files: the title id in an Xbox 360 program's header, the title in a PlayStation 3 game's PARAM.SFO. Both are found in
//! extracted folders and in disc images, with a few small reads.
use std::cmp::Reverse;
use std::collections::HashSet;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Title {
    Skate1,
    Skate2,
    Skate3,
}

impl Title {
    pub fn name(self) -> &'static str {
        match self {
            Title::Skate1 => "skate.",
            Title::Skate2 => "Skate 2",
            Title::Skate3 => "Skate 3",
        }
    }

    /// The engine's own name for it (`--game`), also its folder below `data`; Skate 3 is the normal start.
    pub fn older_id(self) -> Option<&'static str> {
        match self {
            Title::Skate1 => Some("skate"),
            Title::Skate2 => Some("skate2"),
            Title::Skate3 => None,
        }
    }
}

/// The converted files of an older game in a version's `data` folder.
pub fn older_assets(data: &Path, id: &str) -> Option<PathBuf> {
    let base = data.join(id);
    let marker = std::fs::read_to_string(base.join("installation.json")).ok()?;
    let marker: Value = serde_json::from_str(marker.trim_start_matches('\u{feff}')).ok()?;
    // The engine's own rules (setup.rs, installed): what it would refuse is not ready.
    marker.get("version").filter(|n| n.as_u64() == Some(1))?;
    let folder = marker.get("directory")?.as_str()?;
    let name = folder.strip_prefix("installations/")?;
    if name.len() != 32 || !name.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        return None;
    }
    let assets = base.join(folder).join("assets");
    assets.join("private").join("game.json").is_file().then_some(assets)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Console {
    Xbox360,
    Ps3,
}

impl Console {
    pub fn name(self) -> &'static str {
        match self {
            Console::Xbox360 => "Xbox 360",
            Console::Ps3 => "PlayStation 3",
        }
    }
}

/// Ready: converted and playable by the engine. Found: the game's files are there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Ready,
    Found,
}

#[derive(Clone, Debug)]
pub struct Game {
    pub title: Title,
    pub console: Console,
    pub state: State,
    pub path: PathBuf,
}

const SECTOR: u64 = 2048;
/// No header, directory or table read is larger than this.
const MAX_READ: u64 = 1 << 20;
const MAX_SFO: u64 = 1 << 16;
const MAX_SIBLINGS: usize = 200;

/// Where the game partition starts: plain XISO, XGD2, XGD3, XGD1 (as tools/asset_pipeline/xiso.py).
const PARTITIONS: [u64; 4] = [0, 0xFD90000, 0x2080000, 0x18300000];
const XDVDFS_MAGIC: &[u8] = b"MICROSOFT*XBOX*MEDIA";
const XEX_EXECUTION_INFO: u32 = 0x0004_0006;

const XBOX_TITLES: [(u32, Title); 3] = [(0x45410813, Title::Skate1), (0x4541087F, Title::Skate2), (0x454108E6, Title::Skate3)];
/// The PlayStation 3 ids read from real discs. Other regions are recognized by their title.
const PS3_IDS: [(&str, Title); 3] = [("BLUS30253", Title::Skate2), ("BLES00760", Title::Skate3), ("BLUS30464", Title::Skate3)];

/// The game at `path`: a folder, a disc image, default.xex, EBOOT.BIN or PARAM.SFO.
pub fn identify(path: &Path) -> Option<(Title, Console)> {
    if path.is_dir() {
        return child(path, "default.xex").and_then(|p| identify_file(&p))
            .or_else(|| sfo_file(&child(&child(path, "PS3_GAME")?, "PARAM.SFO")?))
            .or_else(|| sfo_file(&child(path, "PARAM.SFO")?));
    }
    if named(path, "EBOOT.BIN") {
        return sfo_file(&child(path.parent()?.parent()?, "PARAM.SFO")?);
    }
    identify_file(path)
}

/// `games`: title, console, state and path of each game, one line per game.
pub fn cli_list(l: &crate::state::Launcher) -> Vec<String> {
    found(l).iter().map(Game::line).collect()
}

/// The player's games as the selected version sees them.
pub fn found(l: &crate::state::Launcher) -> Vec<Game> {
    found_for(l, l.selected())
}

/// The same for version `v`: each version has its own converted files.
pub fn found_for(l: &crate::state::Launcher, v: &Value) -> Vec<Game> {
    let assets = crate::status::current_assets(l);
    let source = l.setting_path("disc").or_else(|| {
        let text = std::fs::read_to_string(assets.ancestors().nth(3)?.join("installation.json")).ok()?;
        serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')).ok()?.get("source")?.as_str().map(str::to_owned)
    });
    list(&l.state_dir, Some(&assets), source.as_deref().map(Path::new), Some(&l.version_dir(v).join("data")))
}

/// `games-add <path>`: the added game's line, or "error" and why not.
pub fn cli_add(l: &crate::state::Launcher, path: &str) -> Vec<String> {
    vec![add(&l.state_dir, Path::new(path)).map_or_else(|e| format!("error\t{e}"), |g| g.line())]
}

impl Game {
    fn line(&self) -> String {
        let state = if self.state == State::Ready { "ready" } else { "found" };
        format!("{}\t{}\t{state}\t{}", self.title.name(), self.console.name(), self.path.display())
    }

    pub fn parse(line: &str) -> Option<Game> {
        let mut f = line.splitn(4, '\t');
        let (title, console, state, path) = (f.next()?, f.next()?, f.next()?, f.next()?);
        Some(Game {
            title: [Title::Skate1, Title::Skate2, Title::Skate3].into_iter().find(|t| t.name() == title)?,
            console: [Console::Xbox360, Console::Ps3].into_iter().find(|c| c.name() == console)?,
            state: if state == "ready" { State::Ready } else { State::Found },
            path: PathBuf::from(path),
        })
    }

    /// The ones the engine plays today; the others are only listed.
    pub fn playable(&self) -> bool {
        self.console == Console::Xbox360 && (self.title == Title::Skate3 || self.title.older_id().is_some())
    }
}

/// Every game the player has, one entry per title and console: the converted install (`assets`), the remembered paths,
/// then what lies beside the disc used at setup (`source`). `data`: where the selected version keeps the older games.
pub fn list(state_dir: &Path, assets: Option<&Path>, source: Option<&Path>, data: Option<&Path>) -> Vec<Game> {
    let mut games: Vec<Game> = Vec::new();
    if let Some(dir) = assets.filter(|a| a.join("private").join("game.json").is_file()) {
        games.push(Game { title: Title::Skate3, console: Console::Xbox360, state: State::Ready, path: dir.to_path_buf() });
    }
    for title in [Title::Skate2, Title::Skate1] {
        if let Some(path) = data.zip(title.older_id()).and_then(|(data, id)| older_assets(data, id)) {
            games.push(Game { title, console: Console::Xbox360, state: State::Ready, path });
        }
    }
    let mut paths = remembered(state_dir);
    if let Some(source) = source {
        paths.extend(beside(source));
    }
    let mut seen = HashSet::new();
    for path in paths {
        if !seen.insert(path.clone()) {
            continue;
        }
        let Some((title, console)) = identify(&path) else { continue };
        if !games.iter().any(|g| (g.title, g.console) == (title, console)) {
            games.push(Game { title, console, state: State::Found, path });
        }
    }
    games.sort_by_key(|g| (g.console, Reverse(g.title)));
    games
}

/// Identifies the game at `path` and remembers it in games.json, the newest first.
pub fn add(state_dir: &Path, path: &Path) -> Result<Game, String> {
    if !path.exists() {
        return Err(format!("{} was not found.", path.display()));
    }
    let Some((title, console)) = identify(path) else {
        return Err("This is not a Skate game the launcher knows. Pick the disc image (.iso) or the game's folder, default.xex (Xbox 360) or EBOOT.BIN (PlayStation 3).".into());
    };
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    if path.to_str().is_none() {
        return Err("The launcher cannot remember this path because of a character in its name. Rename the file or folder and try again.".into());
    }
    let mut paths = remembered(state_dir);
    paths.retain(|p| *p != path);
    paths.insert(0, path.clone());
    save(state_dir, &paths).map_err(|e| format!("The launcher could not save its list of games: {e}"))?;
    Ok(Game { title, console, state: State::Found, path })
}

fn remembered(state_dir: &Path) -> Vec<PathBuf> {
    let Ok(text) = std::fs::read_to_string(state_dir.join("games.json")) else { return Vec::new() };
    let value: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap_or(Value::Null);
    let games = value.get("games").and_then(Value::as_array);
    games.into_iter().flatten().filter_map(Value::as_str).filter(|p| !p.is_empty()).map(PathBuf::from).collect()
}

fn save(state_dir: &Path, paths: &[PathBuf]) -> std::io::Result<()> {
    let games: Vec<&str> = paths.iter().filter_map(|p| p.to_str()).collect();
    let text = serde_json::to_string_pretty(&json!({ "games": games }))?;
    std::fs::create_dir_all(state_dir)?;
    let temp = state_dir.join("games.json.new");
    std::fs::write(&temp, text)?;
    std::fs::rename(&temp, state_dir.join("games.json"))
}

/// The setup disc itself, then the disc images and folders next to it.
fn beside(source: &Path) -> Vec<PathBuf> {
    let game = if named(source, "default.xex") { source.parent().unwrap_or(source) } else { source };
    let mut out = vec![game.to_path_buf()];
    let Some(read) = game.parent().and_then(|folder| std::fs::read_dir(folder).ok()) else { return out };
    let mut siblings: Vec<PathBuf> = read.flatten().map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("iso")) || p.is_dir())
        .collect();
    siblings.sort();
    siblings.truncate(MAX_SIBLINGS);
    out.extend(siblings);
    out
}

fn named(path: &Path, name: &str) -> bool {
    path.file_name().is_some_and(|n| n.eq_ignore_ascii_case(name))
}

/// `name` in `dir`, in any case also where file names are case-sensitive.
fn child(dir: &Path, name: &str) -> Option<PathBuf> {
    let exact = dir.join(name);
    if exact.exists() {
        return Some(exact);
    }
    if cfg!(windows) {
        return None;
    }
    std::fs::read_dir(dir).ok()?.take(1000).flatten().map(|e| e.path()).find(|p| named(p, name))
}

fn open(path: &Path) -> Option<File> {
    // A pipe or device would block on open.
    std::fs::metadata(path).ok().filter(|m| m.is_file())?;
    File::open(path).ok()
}

/// A program, a PARAM.SFO or a disc image, told apart by content.
fn identify_file(path: &Path) -> Option<(Title, Console)> {
    let mut file = open(path)?;
    match read_at(&mut file, 0, 4)?.as_slice() {
        b"XEX2" => xex(&mut file, 0),
        b"\0PSF" => sfo_file(path),
        _ => xbox_disc(&mut file).or_else(|| ps3_disc(&mut file)),
    }
}

fn read_at(file: &mut (impl Read + Seek), at: u64, len: u64) -> Option<Vec<u8>> {
    if len > MAX_READ {
        return None;
    }
    file.seek(SeekFrom::Start(at)).ok()?;
    let mut data = vec![0u8; usize::try_from(len).ok()?];
    file.read_exact(&mut data).ok()?;
    Some(data)
}

fn bytes<const N: usize>(data: &[u8], at: usize) -> Option<[u8; N]> {
    data.get(at..at.checked_add(N)?)?.try_into().ok()
}

fn be32(data: &[u8], at: usize) -> Option<u32> {
    bytes(data, at).map(u32::from_be_bytes)
}

fn le32(data: &[u8], at: usize) -> Option<u32> {
    bytes(data, at).map(u32::from_le_bytes)
}

fn le16(data: &[u8], at: usize) -> Option<u16> {
    bytes(data, at).map(u16::from_le_bytes)
}

/// The title id in the XEX2 header at `base`.
fn xex(file: &mut (impl Read + Seek), base: u64) -> Option<(Title, Console)> {
    let head = read_at(file, base, 0x18)?;
    if !head.starts_with(b"XEX2") {
        return None;
    }
    let count = be32(&head, 0x14).filter(|n| *n <= 256)?;
    let table = read_at(file, base.checked_add(0x18)?, u64::from(count) * 8)?;
    let entry = table.chunks_exact(8).find(|e| be32(e, 0) == Some(XEX_EXECUTION_INFO))?;
    let info = read_at(file, base.checked_add(u64::from(be32(entry, 4)?))?, 16)?;
    let id = be32(&info, 12)?;
    XBOX_TITLES.iter().find(|(known, _)| *known == id).map(|(_, title)| (*title, Console::Xbox360))
}

fn xbox_disc(file: &mut (impl Read + Seek)) -> Option<(Title, Console)> {
    for base in PARTITIONS {
        let Some(head) = read_at(file, base + 32 * SECTOR, 28).filter(|h| h.starts_with(XDVDFS_MAGIC)) else { continue };
        let root = read_at(file, base + u64::from(le32(&head, 20)?) * SECTOR, u64::from(le32(&head, 24)?))?;
        return xex(file, base + u64::from(xdvdfs_find(&root, b"default.xex")?) * SECTOR);
    }
    None
}

/// The first sector of the file `name` in an XDVDFS directory: a binary tree with child offsets in 4-byte units.
fn xdvdfs_find(dir: &[u8], name: &[u8]) -> Option<u32> {
    let (mut pending, mut seen) = (vec![0u16], HashSet::new());
    while let Some(offset) = pending.pop() {
        if !seen.insert(offset) {
            continue;
        }
        let Some(entry) = dir.get(usize::from(offset) * 4..).filter(|e| e.len() >= 14) else { continue };
        let (left, right) = (le16(entry, 0)?, le16(entry, 2)?);
        if left == 0xFFFF && right == 0xFFFF {
            continue;
        }
        let is_folder = entry[12] & 0x10 != 0;
        if !is_folder && entry.get(14..14 + usize::from(entry[13])).is_some_and(|n| n.eq_ignore_ascii_case(name)) {
            return le32(entry, 4);
        }
        pending.extend([left, right].into_iter().filter(|c| !matches!(c, 0 | 0xFFFF)));
    }
    None
}

fn ps3_disc(file: &mut (impl Read + Seek)) -> Option<(Title, Console)> {
    ps3_disc_sfo(file).and_then(|data| sfo(&data)).or_else(|| {
        // The second sector names the disc's id ("BLUS-30464").
        let head = read_at(file, SECTOR, 0x30)?;
        let code = String::from_utf8_lossy(head.strip_prefix(b"PlayStation3\0\0\0\0")?).replace('-', "");
        ps3_id(code.trim_matches(['\0', ' ']))
    })
}

fn ps3_disc_sfo(file: &mut (impl Read + Seek)) -> Option<Vec<u8>> {
    let volume = read_at(file, 16 * SECTOR, SECTOR)?;
    if !volume.starts_with(b"\x01CD001") {
        return None;
    }
    let root = read_at(file, u64::from(le32(&volume, 156 + 2)?) * SECTOR, u64::from(le32(&volume, 156 + 10)?))?;
    let (sector, size) = iso9660_find(&root, b"PS3_GAME", true)?;
    let folder = read_at(file, u64::from(sector) * SECTOR, u64::from(size))?;
    let (sector, size) = iso9660_find(&folder, b"PARAM.SFO", false)?;
    read_at(file, u64::from(sector) * SECTOR, u64::from(size).min(MAX_SFO))
}

/// First sector and size of `name` in an ISO9660 directory. A record never crosses a sector; zeros fill the rest.
fn iso9660_find(dir: &[u8], name: &[u8], folder: bool) -> Option<(u32, u32)> {
    for sector in dir.chunks(SECTOR as usize) {
        let mut rest = sector;
        while let Some(length) = rest.first().map(|n| usize::from(*n)).filter(|n| *n >= 34) {
            let Some(record) = rest.get(..length) else { break };
            let found = record.get(33..33 + usize::from(record[32])).and_then(|n| n.split(|c| *c == b';').next());
            if (record[25] & 2 != 0) == folder && found.is_some_and(|n| n.eq_ignore_ascii_case(name)) {
                return Some((le32(record, 2)?, le32(record, 10)?));
            }
            rest = &rest[length..];
        }
    }
    None
}

fn sfo_file(path: &Path) -> Option<(Title, Console)> {
    let mut data = Vec::new();
    open(path)?.take(MAX_SFO).read_to_end(&mut data).ok()?;
    sfo(&data)
}

/// The game a PARAM.SFO belongs to. Only a disc game (DG) or a game on the hard disk (HG) counts: updates, add-ons and
/// saves carry the game's title too.
fn sfo(data: &[u8]) -> Option<(Title, Console)> {
    if !data.starts_with(b"\0PSF") || !matches!(sfo_text(data, "CATEGORY")?.as_str(), "DG" | "HG") {
        return None;
    }
    sfo_text(data, "TITLE").and_then(|t| ps3_title(&t)).or_else(|| ps3_id(&sfo_text(data, "TITLE_ID")?))
}

fn sfo_text(data: &[u8], key: &str) -> Option<String> {
    let (keys, values, count) = (le32(data, 8)? as usize, le32(data, 12)? as usize, le32(data, 16)?.min(256) as usize);
    for i in 0..count {
        let entry = data.get(20 + i * 16..36 + i * 16)?;
        let name = data.get(keys.checked_add(usize::from(le16(entry, 0)?))?..)?.split(|c| *c == 0).next()?;
        if name == key.as_bytes() {
            let at = values.checked_add(le32(entry, 12)? as usize)?;
            let text = data.get(at..at.checked_add(le32(entry, 4)? as usize)?)?;
            return Some(String::from_utf8_lossy(text).trim_end_matches('\0').to_owned());
        }
    }
    None
}

/// Case, spaces, punctuation and trademark signs vary between releases.
fn ps3_title(text: &str) -> Option<(Title, Console)> {
    let plain: String = text.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect();
    let title = match plain.as_str() {
        "skate" => Title::Skate1,
        "skate2" => Title::Skate2,
        "skate3" => Title::Skate3,
        _ => return None,
    };
    Some((title, Console::Ps3))
}

fn ps3_id(id: &str) -> Option<(Title, Console)> {
    PS3_IDS.iter().find(|(known, _)| *known == id).map(|(_, title)| (*title, Console::Ps3))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    const S: usize = SECTOR as usize;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("skate-launcher-games-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn put(data: &mut [u8], at: usize, part: &[u8]) {
        data[at..at + part.len()].copy_from_slice(part);
    }

    fn xex_bytes(id: u32) -> Vec<u8> {
        let mut x = vec![0u8; 0x60];
        put(&mut x, 0, b"XEX2");
        put(&mut x, 0x14, &2u32.to_be_bytes());
        put(&mut x, 0x18, &0x0001_0001u32.to_be_bytes());
        put(&mut x, 0x20, &XEX_EXECUTION_INFO.to_be_bytes());
        put(&mut x, 0x24, &0x40u32.to_be_bytes());
        put(&mut x, 0x4C, &id.to_be_bytes());
        x
    }

    fn sfo_bytes(fields: &[(&str, &str)]) -> Vec<u8> {
        let (mut index, mut keys, mut values): (Vec<u8>, Vec<u8>, Vec<u8>) = (Vec::new(), Vec::new(), Vec::new());
        for (key, value) in fields {
            index.extend((keys.len() as u16).to_le_bytes());
            index.extend(0x204u16.to_le_bytes());
            index.extend((value.len() as u32 + 1).to_le_bytes());
            index.extend((value.len() as u32 + 1).to_le_bytes());
            index.extend((values.len() as u32).to_le_bytes());
            keys.extend(key.bytes().chain([0]));
            values.extend(value.bytes().chain([0]));
        }
        let mut out = b"\0PSF\x01\x01\0\0".to_vec();
        out.extend((20 + index.len() as u32).to_le_bytes());
        out.extend((20 + index.len() as u32 + keys.len() as u32).to_le_bytes());
        out.extend((fields.len() as u32).to_le_bytes());
        out.extend([index, keys, values].concat());
        out
    }

    fn disc_sfo(title: &str, id: &str) -> Vec<u8> {
        sfo_bytes(&[("CATEGORY", "DG"), ("TITLE", title), ("TITLE_ID", id)])
    }

    /// Root directory in sector 33 (a "data" folder, default.xex as its right child), the program in sector 34.
    fn xbox_iso(base: usize, id: u32) -> Vec<u8> {
        let mut d = vec![0u8; base + 35 * S];
        put(&mut d, base + 32 * S, XDVDFS_MAGIC);
        put(&mut d, base + 32 * S + 20, &33u32.to_le_bytes());
        put(&mut d, base + 32 * S + 24, &(S as u32).to_le_bytes());
        let root = base + 33 * S;
        d[root..root + S].fill(0xFF);
        let mut entry = |at: usize, right: u16, sector: u32, attributes: u8, name: &[u8]| {
            put(&mut d, root + at, &0u16.to_le_bytes());
            put(&mut d, root + at + 2, &right.to_le_bytes());
            put(&mut d, root + at + 4, &sector.to_le_bytes());
            put(&mut d, root + at + 8, &0x60u32.to_le_bytes());
            put(&mut d, root + at + 12, &[attributes, name.len() as u8]);
            put(&mut d, root + at + 14, name);
        };
        entry(0, 5, 40, 0x10, b"data");
        entry(20, 0, 34, 0x80, b"Default.xex");
        put(&mut d, base + 34 * S, &xex_bytes(id));
        d
    }

    fn iso_record(name: &[u8], sector: u32, size: u32, folder: bool) -> Vec<u8> {
        let mut r = vec![0u8; (33 + name.len()).next_multiple_of(2)];
        r[0] = r.len() as u8;
        put(&mut r, 2, &sector.to_le_bytes());
        put(&mut r, 10, &size.to_le_bytes());
        r[25] = if folder { 2 } else { 0 };
        r[32] = name.len() as u8;
        put(&mut r, 33, name);
        r
    }

    /// Volume in sector 16, a two-sector root in 17 (PS3_GAME in its second sector), PS3_GAME in 19, PARAM.SFO in 20.
    fn ps3_iso(sfo: &[u8]) -> Vec<u8> {
        let mut d = vec![0u8; 21 * S];
        put(&mut d, S, b"PlayStation3\0\0\0\0BLUS-30464                      ");
        put(&mut d, 16 * S, b"\x01CD001");
        put(&mut d, 16 * S + 156, &iso_record(&[0], 17, 2 * S as u32, true));
        put(&mut d, 17 * S, &iso_record(&[0], 17, 2 * S as u32, true));
        put(&mut d, 18 * S, &iso_record(b"PS3_GAME", 19, S as u32, true));
        put(&mut d, 19 * S, &iso_record(b"PARAM.SFO;1", 20, sfo.len() as u32, false));
        put(&mut d, 20 * S, sfo);
        d
    }

    #[test]
    fn a_game_survives_its_text_line() {
        for (title, console, state) in [(Title::Skate1, Console::Ps3, State::Found), (Title::Skate3, Console::Xbox360, State::Ready)] {
            let g = Game::parse(&Game { title, console, state, path: PathBuf::from("a b/c.iso") }.line()).unwrap();
            assert_eq!((g.title, g.console, g.state, g.path), (title, console, state, PathBuf::from("a b/c.iso")));
        }
        assert!(Game::parse("Skate 4\tXbox 360\tready\tx").is_none());
        assert!(Game::parse("").is_none());
    }

    #[test]
    fn a_program_header_gives_the_title() {
        for (id, title) in XBOX_TITLES {
            assert_eq!(xex(&mut Cursor::new(xex_bytes(id)), 0), Some((title, Console::Xbox360)));
        }
        assert_eq!(xex(&mut Cursor::new(xex_bytes(0x12345678)), 0), None, "another game");
    }

    #[test]
    fn an_xbox_disc_is_read_at_each_partition_offset() {
        for base in [0, 0x2080000] {
            assert_eq!(xbox_disc(&mut Cursor::new(xbox_iso(base, 0x4541087F))), Some((Title::Skate2, Console::Xbox360)));
        }
    }

    #[test]
    fn a_param_sfo_is_matched_by_title_then_id() {
        let game = |title, id| sfo(&disc_sfo(title, id)).map(|(t, _)| t);
        assert_eq!(game("skate.", "X"), Some(Title::Skate1));
        assert_eq!(game("SKATE\u{2122} 2", "X"), Some(Title::Skate2));
        assert_eq!(game("Skate 3", "X"), Some(Title::Skate3));
        assert_eq!(game("Another name", "BLES00760"), Some(Title::Skate3));
        assert_eq!(game("Skateboard Park", "X"), None);
        assert_eq!(sfo(&sfo_bytes(&[("CATEGORY", "GD"), ("TITLE", "Skate 3")])), None, "an update or add-on");
    }

    #[test]
    fn a_ps3_disc_gives_its_param_sfo_or_its_disc_id() {
        let read = |d: Vec<u8>| ps3_disc(&mut Cursor::new(d));
        assert_eq!(read(ps3_iso(&disc_sfo("Skate 2", "X"))), Some((Title::Skate2, Console::Ps3)));
        assert_eq!(read(ps3_iso(&[0x5A; 64])), Some((Title::Skate3, Console::Ps3)), "an unreadable PARAM.SFO falls back to the disc id");
    }

    #[test]
    fn damaged_files_never_panic() {
        let whole = [xex_bytes(0x454108E6), disc_sfo("Skate 3", "BLES00760")];
        for data in &whole {
            for end in 0..data.len() {
                xex(&mut Cursor::new(&data[..end]), 0);
                sfo(&data[..end]);
            }
        }
        let sfo_iso = ps3_iso(&whole[1]);
        for (data, sectors) in [(xbox_iso(0, 0x454108E6), 32..35), (sfo_iso, 16..21)] {
            let mut disc = Cursor::new(data);
            for at in sectors.flat_map(|s| s * S..s * S + 200) {
                let old = disc.get_ref()[at];
                for bad in [0, 0x7F, 0xFF] {
                    disc.get_mut()[at] = bad;
                    xbox_disc(&mut disc);
                    ps3_disc(&mut disc);
                }
                disc.get_mut()[at] = old;
            }
        }
    }

    #[test]
    fn every_kind_of_path_is_identified() {
        let dir = temp("identify");
        let game = dir.join("ps3").join("PS3_GAME");
        std::fs::create_dir_all(game.join("USRDIR")).unwrap();
        std::fs::write(game.join("PARAM.SFO"), disc_sfo("skate.", "X")).unwrap();
        std::fs::write(game.join("USRDIR").join("EBOOT.BIN"), b"SCE\0").unwrap();
        for path in [dir.join("ps3"), game.clone(), game.join("PARAM.SFO"), game.join("USRDIR").join("EBOOT.BIN")] {
            assert_eq!(identify(&path), Some((Title::Skate1, Console::Ps3)), "{}", path.display());
        }
        std::fs::create_dir_all(dir.join("x360")).unwrap();
        std::fs::write(dir.join("x360").join("Default.xex"), xex_bytes(0x45410813)).unwrap();
        for path in [dir.join("x360"), dir.join("x360").join("Default.xex")] {
            assert_eq!(identify(&path), Some((Title::Skate1, Console::Xbox360)), "{}", path.display());
        }
        std::fs::write(dir.join("a.iso"), xbox_iso(0, 0x454108E6)).unwrap();
        std::fs::write(dir.join("b.iso"), ps3_iso(&disc_sfo("Skate 3", "X"))).unwrap();
        std::fs::write(dir.join("empty.iso"), b"").unwrap();
        assert_eq!(identify(&dir.join("a.iso")), Some((Title::Skate3, Console::Xbox360)));
        assert_eq!(identify(&dir.join("b.iso")), Some((Title::Skate3, Console::Ps3)));
        assert_eq!(identify(&dir.join("empty.iso")), None);
        assert_eq!(identify(&dir), None, "deeper folders are not searched");
        assert_eq!(identify(&dir.join("missing")), None);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn list_merges_every_source_and_sorts() {
        let dir = temp("list");
        let (state, discs, assets) = (dir.join("state"), dir.join("discs"), dir.join("assets"));
        for d in [&state, &discs, &assets.join("private"), &discs.join("two"), &dir.join("far")] {
            std::fs::create_dir_all(d).unwrap();
        }
        assert!(list(&state, Some(&assets), None, None).is_empty(), "no converted install, nothing remembered");
        std::fs::write(assets.join("private").join("game.json"), "{}").unwrap();
        std::fs::write(discs.join("three.iso"), xbox_iso(0, 0x454108E6)).unwrap();
        std::fs::write(discs.join("two").join("default.xex"), xex_bytes(0x4541087F)).unwrap();
        std::fs::write(discs.join("notes.txt"), "x").unwrap();
        std::fs::write(discs.join("broken.iso"), "x").unwrap();
        std::fs::write(dir.join("far").join("one.iso"), xbox_iso(0, 0x45410813)).unwrap();
        std::fs::write(dir.join("far").join("ps3.iso"), ps3_iso(&disc_sfo("Skate 3", "X"))).unwrap();
        add(&state, &dir.join("far").join("one.iso")).unwrap();
        add(&state, &dir.join("far").join("ps3.iso")).unwrap();

        let found = |assets: Option<&Path>, source: &Path| -> Vec<(Console, Title, State)> {
            list(&state, assets, Some(source), None).iter().map(|g| (g.console, g.title, g.state)).collect()
        };
        let expected = |state| vec![
            (Console::Xbox360, Title::Skate3, state),
            (Console::Xbox360, Title::Skate2, State::Found),
            (Console::Xbox360, Title::Skate1, State::Found),
            (Console::Ps3, Title::Skate3, State::Found),
        ];
        assert_eq!(found(Some(&assets), &discs.join("three.iso")), expected(State::Ready), "Ready wins over the disc image");
        assert_eq!(found(None, &discs.join("two").join("default.xex")), expected(State::Found), "default.xex: beside its folder");

        std::fs::remove_file(dir.join("far").join("ps3.iso")).unwrap();
        assert_eq!(found(None, &discs.join("three.iso")).len(), 3, "a remembered path that is gone is skipped");
        std::fs::write(state.join("games.json"), "not json").unwrap();
        assert_eq!(found(None, &discs.join("three.iso")).len(), 2, "a damaged games.json counts as empty");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_converted_older_game_is_ready_and_a_broken_install_is_only_found() {
        let dir = temp("older");
        let (state, data) = (dir.join("state"), dir.join("data"));
        std::fs::write(dir.join("two.iso"), xbox_iso(0, 0x4541087F)).unwrap();
        add(&state, &dir.join("two.iso")).unwrap();
        let shown = || list(&state, None, None, Some(&data)).iter().map(|g| (g.title, g.state, g.playable())).collect::<Vec<_>>();
        assert_eq!(shown(), [(Title::Skate2, State::Found, true)]);
        let private = data.join("skate2").join("installations").join("a".repeat(32)).join("assets").join("private");
        std::fs::create_dir_all(&private).unwrap();
        std::fs::write(data.join("skate2").join("installation.json"), format!(r#"{{"version":1,"directory":"installations/{}"}}"#, "a".repeat(32))).unwrap();
        assert_eq!(shown(), [(Title::Skate2, State::Found, true)], "setup did not finish");
        std::fs::write(private.join("game.json"), "{}").unwrap();
        assert_eq!(shown(), [(Title::Skate2, State::Ready, true)]);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn add_remembers_a_game_once_and_refuses_anything_else() {
        let dir = temp("add");
        let state = dir.join("state");
        std::fs::write(dir.join("two.iso"), xbox_iso(0, 0x4541087F)).unwrap();
        std::fs::write(dir.join("other.iso"), xbox_iso(0, 1)).unwrap();
        for _ in 0..2 {
            let game = add(&state, &dir.join("two.iso")).unwrap();
            assert_eq!((game.title, game.console, game.state), (Title::Skate2, Console::Xbox360, State::Found));
        }
        assert_eq!(remembered(&state), [dir.join("two.iso")]);
        assert_eq!(list(&state, None, None, None).len(), 1);
        assert!(add(&state, &dir.join("other.iso")).is_err());
        assert!(add(&state, &dir.join("missing.iso")).unwrap_err().contains("not found"));
        assert_eq!(remembered(&state).len(), 1);
        std::fs::remove_dir_all(&dir).ok();
    }
}
