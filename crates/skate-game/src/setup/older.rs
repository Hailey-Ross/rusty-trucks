//! `--game skate2 [--source <disc>]`: an older game's own data folder, docs/hails-additions/65-other-skate-games.md#starting-it
use super::{dev_setup, installed, mark_stale, run_setup};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The games `tools/older_games/setup.py` converts; the folder below `data` has the same name.
const GAMES: [&str; 2] = ["skate2", "skate"];

fn value(args: &[OsString], name: &str) -> Option<OsString> {
    args.iter().skip_while(|a| *a != name).nth(1).cloned()
}

/// The older game the command line asks for; `skate3` is the normal start.
fn game(args: &[OsString]) -> Result<Option<&'static str>, String> {
    let Some(name) = value(args, "--game") else { return Ok(None) };
    if name == "skate3" {
        return Ok(None);
    }
    GAMES.into_iter().find(|g| name == *g).map(Some).ok_or_else(|| format!("--game: {name:?} is not a game this version can play"))
}

pub(super) fn wanted() -> Result<Option<&'static str>, String> {
    game(&std::env::args_os().collect::<Vec<_>>())
}

/// What a start needs: the files as they are (and whether a newer converter exists), or setup.
#[derive(Debug, PartialEq)]
enum Start {
    Play { stale: bool },
    SetUp,
}

fn start(converted_by: Option<&str>, expected: Option<&str>, refresh: bool) -> Start {
    match converted_by {
        Some(version) if !refresh => Start::Play { stale: expected.is_some_and(|e| e != version) },
        _ => Start::SetUp,
    }
}

/// The folder the games' files live in: beside the program, or beside `bin/` in a checkout and in the Linux and macOS
/// packages, whose updates replace `bin/`.
fn data_dir(exe_dir: &Path) -> PathBuf {
    exe_dir.parent().filter(|top| exe_dir.ends_with("bin") && top.join("tools/setup.py").is_file()).unwrap_or(exe_dir).join("data")
}

/// The game's asset folder, converted from the player's disc first when it is not there yet.
pub(super) fn asset_root(game: &str) -> Result<PathBuf, String> {
    let args: Vec<_> = std::env::args_os().collect();
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let root = exe.parent().ok_or("No executable directory")?;
    let data = data_dir(root);
    let base = data.join(game);
    let expected = std::fs::read_to_string(root.join("release.json")).ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(text.trim_start_matches('\u{feff}')).ok())
        .and_then(|release| release["older_games"][game].as_str().map(str::to_owned));
    // A marker that cannot be read is no installation: setup writes a new one.
    let existing = installed(&base).unwrap_or_else(|e| { eprintln!("SETUP: {game}: {e}"); None }).filter(|(assets, _)| assets.join("private/game.json").is_file());
    let version = existing.as_ref().map(|(_, marker)| marker["pipelines"]["older_games"].as_str().unwrap_or_default());
    if let (Start::Play { stale }, Some((assets, _))) = (start(version, expected.as_deref(), args.iter().any(|a| a == "--refresh-assets")), &existing) {
        if stale {
            eprintln!("SETUP: {game}'s files were converted by an older version; the PC overlay offers a refresh");
            mark_stale(game);
        }
        return Ok(assets.clone());
    }
    let source = value(&args, "--source").map(PathBuf::from)
        .or_else(|| existing.as_ref().and_then(|(_, marker)| marker["source"].as_str().map(PathBuf::from)))
        .ok_or("This game has not been set up. Start it with --source and your own disc image or folder")?;
    if !source.exists() {
        return Err(format!("The disc this game is set up from is not there: {}", source.display()));
    }
    convert(root, &data, game, &source, &exe)?;
    installed(&base)?.map(|(assets, _)| assets).ok_or_else(|| "Setup did not publish a complete installation".into())
}

fn convert(root: &Path, data: &Path, game: &str, source: &Path, exe: &Path) -> Result<(), String> {
    let mut command = dev_setup(root).ok_or("The setup helper is missing. Unpack the complete package")?;
    command.arg("--game").arg(game).arg("--source").arg(source).arg("--base").arg(data).arg("--game-exe").arg(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    run_setup(command, &data.join(game), true).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(text: &str) -> Vec<OsString> {
        text.split(' ').map(OsString::from).collect()
    }

    #[test]
    fn the_command_line_picks_the_game() {
        assert_eq!(game(&args("exe --mute")), Ok(None));
        assert_eq!(game(&args("exe --game skate3")), Ok(None));
        assert_eq!(game(&args("exe --game skate2 --mute")), Ok(Some("skate2")));
        assert_eq!(game(&args("exe --game skate")), Ok(Some("skate")));
        assert!(game(&args("exe --game ../elsewhere")).is_err());
        assert_eq!(value(&args("exe --source D:/disc"), "--source"), Some("D:/disc".into()));
        assert_eq!(value(&args("exe --source"), "--source"), None);
    }

    #[test]
    fn the_games_files_stay_out_of_a_bin_folder_that_updates_replace() {
        let top = std::env::temp_dir().join(format!("older-data-{}", std::process::id()));
        std::fs::create_dir_all(top.join("tools")).unwrap();
        assert_eq!(data_dir(&top.join("bin")), top.join("bin/data"), "no setup beside it");
        std::fs::write(top.join("tools/setup.py"), "").unwrap();
        assert_eq!(data_dir(&top.join("bin")), top.join("data"));
        assert_eq!(data_dir(&top), top.join("data"));
        std::fs::remove_dir_all(&top).unwrap();
    }

    #[test]
    fn converted_files_are_played_until_a_refresh_is_asked_for() {
        assert_eq!(start(None, Some("a"), false), Start::SetUp);
        assert_eq!(start(Some("a"), Some("a"), false), Start::Play { stale: false });
        assert_eq!(start(Some("a"), None, false), Start::Play { stale: false });
        assert_eq!(start(Some("a"), Some("b"), false), Start::Play { stale: true });
        assert_eq!(start(Some("a"), Some("a"), true), Start::SetUp);
    }
}
