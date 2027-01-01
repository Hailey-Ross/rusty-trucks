//! A new mod folder to start from.
use serde_json::json;
use std::path::{Path, PathBuf};

const MANIFEST: &str = include_str!("../starter/mod.json");
const SCRIPT: &str = include_str!("../starter/main.lua");

/// Makes `parent/name`. The id is `mymods.` and the name's letters and digits.
pub fn make(parent: &Path, name: &str, author: &str, game: &str) -> Result<PathBuf, String> {
    let name = name.trim();
    let slug: String = name.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    if !slug.starts_with(|c: char| c.is_ascii_lowercase()) {
        return Err("Start the name with a letter from A to Z.".into());
    }
    if slug.len() > 50 || name.chars().any(|c| c.is_control() || r#"<>:"/\|?*"#.contains(c)) || name.ends_with('.') {
        return Err("Use a shorter name without any of < > : \" / \\ | ? * in it.".into());
    }
    let folder = parent.join(name);
    if folder.exists() {
        return Err(format!("{} already exists. Pick another name.", folder.display()));
    }
    let author = if author.trim().is_empty() { "Your name" } else { author.trim() };
    let mut text = MANIFEST.replace("\r\n", "\n");
    for (key, old, new) in [
        ("id", "mymods.starter", format!("mymods.{slug}").as_str()),
        ("game", "skate3", game),
        ("name", "STARTER_NAME", name),
        ("author", "Your name", author),
    ] {
        let line = format!("\"{key}\": \"{old}\"");
        debug_assert!(text.contains(&line));
        text = text.replacen(&line, &format!("\"{key}\": {}", json!(new)), 1);
    }
    let write = || -> std::io::Result<()> {
        std::fs::create_dir_all(&folder)?;
        std::fs::write(folder.join("mod.json"), text)?;
        std::fs::write(folder.join("main.lua"), SCRIPT.replace("STARTER_NAME", name))
    };
    write().map_err(|e| format!("{} cannot be made: {e}", folder.display()))?;
    Ok(folder)
}
