//! The same tools as commands, for scripts and people who like a terminal.
use crate::art::{self, Area, SheetOptions};
use std::path::{Path, PathBuf};

const HELP: &str = "Rusty Trucks mod kit

  skate-mod-kit                                   open the app
  skate-mod-kit new <name> [--in <folder>] [--author <you>]
                                                  a starter mod folder
  skate-mod-kit check <folder or zip>...          find mistakes before the game does
  skate-mod-kit deck <picture> [--area graphic|grip] [--out <file.png>]
                                                  one upright picture -> the underside (or top) of a board
  skate-mod-kit sheet <gif or folder> [--area graphic|grip] [--size 0.8] [--along 0.5]
                      [--frames 128] [--fps <n>] [--max-side 4096] [--out <file.png>]
                                                  a GIF or a folder of pictures -> a moving picture
";

struct Args {
    plain: Vec<String>,
    named: Vec<(String, String)>,
}

impl Args {
    fn read(args: &[String], known: &[&str]) -> Result<Self, String> {
        let mut out = Self { plain: vec![], named: vec![] };
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            match arg.strip_prefix("--") {
                None => out.plain.push(arg.clone()),
                Some(name) if known.contains(&name) => {
                    let value = args.next().ok_or_else(|| format!("--{name} needs a value."))?;
                    out.named.push((name.to_owned(), value.clone()));
                }
                Some(_) => return Err(format!("{arg} is not an option here.")),
            }
        }
        Ok(out)
    }

    fn get(&self, name: &str) -> Option<&str> {
        self.named.iter().rev().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }

    fn number<T: std::str::FromStr>(&self, name: &str, default: T) -> Result<T, String> {
        self.get(name).map_or(Ok(default), |v| v.parse().map_err(|_| format!("--{name} {v} is not a number that fits.")))
    }

    fn area(&self) -> Result<Option<Area>, String> {
        self.get("area").map(|a| Area::parse(a).ok_or_else(|| "--area is graphic (underneath) or grip (the top).".to_owned())).transpose()
    }

    fn one(&self, what: &str) -> Result<PathBuf, String> {
        match self.plain.as_slice() {
            [one] => Ok(PathBuf::from(one)),
            _ => Err(format!("Give one {what}.")),
        }
    }
}

/// Runs a command; the exit code.
pub fn run(args: &[String]) -> i32 {
    match command(args) {
        Ok(good) => i32::from(!good),
        Err(e) => {
            eprintln!("Could not do that: {e}");
            2
        }
    }
}

fn command(args: &[String]) -> Result<bool, String> {
    let (name, rest) = args.split_first().ok_or("Name a command.")?;
    match name.as_str() {
        "help" | "--help" | "-h" => print!("{HELP}"),
        "new" => {
            let args = Args::read(rest, &["in", "author"])?;
            let [name] = args.plain.as_slice() else { return Err("Give one name, in quotes if it has spaces.".into()) };
            let made = crate::starter::make(Path::new(args.get("in").unwrap_or(".")), name, args.get("author").unwrap_or(""), skate_mods::SKATE3)?;
            println!("Made {}. Put the folder in the game's mods folder, then open main.lua.", made.display());
        }
        "check" => {
            let args = Args::read(rest, &[])?;
            if args.plain.is_empty() {
                return Err("Give a mod folder or ZIP.".into());
            }
            let mut good = true;
            for package in &args.plain {
                let report = crate::check::check(Path::new(package));
                println!("{package}");
                for line in &report.problems {
                    println!("  Fix: {line}");
                }
                for line in &report.hints {
                    println!("  Look at: {line}");
                }
                if report.problems.is_empty() && report.hints.is_empty() {
                    println!("  No mistakes found.");
                }
                good &= report.problems.is_empty();
            }
            return Ok(good);
        }
        "deck" => {
            let args = Args::read(rest, &["area", "out"])?;
            let source = args.one("picture")?;
            let area = args.area()?.unwrap_or(Area::Graphic);
            let out = args.get("out").map_or_else(|| art::beside(&source, area.name()), PathBuf::from);
            let lua = art::deck(&source, &out, area)?;
            println!("Made {}. In main.lua, inside deck = {{ ... }}:\n  {} = {lua},", out.display(), area.name());
        }
        "sheet" => {
            let args = Args::read(rest, &["area", "size", "along", "frames", "fps", "max-side", "out"])?;
            let source = args.one("GIF or folder")?;
            let base = SheetOptions::default();
            let options = SheetOptions {
                area: args.area()?,
                size: args.number("size", base.size)?,
                along: args.number("along", base.along)?,
                frames: args.number("frames", base.frames)?,
                fps: args.get("fps").map(|_| args.number("fps", 0.0)).transpose()?,
                max_side: args.number("max-side", base.max_side)?,
            };
            let out = args.get("out").map_or_else(|| art::beside(&source, "sheet"), PathBuf::from);
            let made = art::sheet(&source, &out, &options)?;
            let field = options.area.unwrap_or(Area::Graphic).name();
            println!("Made {} ({} x {}). In main.lua:\n  {field} = {},", out.display(), made.size.0, made.size.1, made.lua);
        }
        other => return Err(format!("{other} is not a command. Try: skate-mod-kit help")),
    }
    Ok(true)
}
