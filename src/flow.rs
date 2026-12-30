// SPDX-License-Identifier: GPL-3.0-or-later
//! Based on src/flow.rs of mmnbass's pocket-plugin-System32 (https://github.com/mmnbass/pocket-plugin-System32,
//! GPL-3.0-or-later), adapted for the Model 1 core in November 2026.
//!
//! What the plugin does and says, apart from the plugin API (so that it can be run from a command line too).
//! The SD card is the folder `root` (the hosts mount it as "pocket"). Everything read is in root/Assets/segamodel1/common,
//! and only <game>.bin (and its ".bin.tmp") is ever written there; besides, a game's empty save files are made in
//! root/Saves/segamodel1/common where they do not exist yet (an existing save is never touched).
//! The messages are short lines: pupdate cuts a long one off at the window's edge.

use crate::rom::{self, Built};
use std::path::{Path, PathBuf};

pub const COMMON: &str = "Assets/segamodel1/common";
pub const SAVES: &str = "Saves/segamodel1/common";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const REPLACE: &str = "Replace them";
pub const KEEP: &str = "Keep the existing files";

#[derive(Debug, PartialEq)]
pub enum Reply {
    Choice { name: String, query: String, choices: Vec<String> },
    Exit,
}

/// images that are built but would replace a different file: waiting for the user's answer
pub struct Pending {
    pub waiting: Vec<(String, PathBuf, Vec<u8>)>,
}

/// `zips`: the MAME zips the games' descriptions name (the plugin itself knows no game)
fn help(zips: &[String], out: &mut dyn FnMut(&str)) {
    out("How to use:");
    out(&format!("  1. Copy your MAME ROM zips into {COMMON} on the SD card."));
    if !zips.is_empty() {
        out("     The games' files are normally in these zips:");
        for line in zips.chunks(5) {
            out(&format!("       {}", line.join(", ")));
        }
    }
    out("  2. Run this plugin again.");
    out("Merged, split and non-merged sets all work: files are found by checksum.");
    out("ROMs are not included with the core or this plugin.");
}

fn write(title: &str, path: &Path, img: &[u8], out: &mut dyn FnMut(&str)) {
    let name = path.file_name().unwrap().to_string_lossy();
    match rom::write_image(path, img) {
        Ok(()) => out(&format!("{title}: {name} written ({} MB, CRC {:08x})", img.len() >> 20, rom::crc32(img))),
        Err(e) => out(&format!("{title}: FAILED to write {name}: {e}")),
    }
}

/// an image of the older, larger form replaced by the packed one with the same contents
fn shrink(title: &str, path: &Path, img: &[u8], out: &mut dyn FnMut(&str)) {
    let name = path.file_name().unwrap().to_string_lossy();
    match rom::write_image(path, img) {
        Ok(()) => out(&format!("{title}: {name} made smaller ({} -> {} MB): loads faster", rom::SIZE >> 20, img.len() >> 20)),
        Err(e) => out(&format!("{title}: FAILED to write {name}: {e}")),
    }
}

/// the game's save files where there are none yet (core 1.0.0 saves only into files that exist)
fn saves(root: &Path, desc: &rom::Desc, out: &mut dyn FnMut(&str)) {
    let mut made = Vec::new();
    for (name, size) in &desc.saves {
        match rom::create_save(&root.join(SAVES).join(name), *size) {
            Ok(true) => made.push(name.clone()),
            Ok(false) => {}
            Err(e) => out(&format!("{}: FAILED to make the empty save {name}: {e}", desc.title)),
        }
    }
    if !made.is_empty() {
        out(&format!("{}: empty save files made: {}", desc.title, made.join(", ")));
    }
}

pub fn start(root: &Path, out: &mut dyn FnMut(&str)) -> (Option<Pending>, Reply) {
    out(&format!("Sega Model 1 ROMs {VERSION}"));
    out("Builds the ROM images of the Sega Model 1 core from your own MAME ROM sets.");
    let dir = root.join(COMMON);
    if !dir.is_dir() {
        out(&format!("There is no {COMMON} folder on the SD card."));
        out("Install the Sega Model 1 core first.");
        return (None, Reply::Exit);
    }
    let mut descs: Vec<PathBuf> = match std::fs::read_dir(&dir) {
        Ok(r) => r
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_file() && p.extension().map(|x| x.eq_ignore_ascii_case("m1g")).unwrap_or(false))
            .collect(),
        Err(e) => {
            out(&format!("Cannot list {COMMON}: {e}"));
            return (None, Reply::Exit);
        }
    };
    descs.sort();
    if descs.is_empty() {
        out(&format!("There are no game descriptions (*.m1g) in {COMMON}."));
        out("They come with the core: install it again.");
        return (None, Reply::Exit);
    }
    let src = match rom::Sources::scan(&dir) {
        Ok(s) => s,
        Err(e) => {
            out(&format!("Cannot list {COMMON}: {e}"));
            return (None, Reply::Exit);
        }
    };
    for z in &src.unreadable {
        out(&format!("(cannot read {z}: not a zip file, or damaged)"));
    }
    if src.count() == 0 {
        out(&format!("There are no zip files in {COMMON}."));
    }
    let mut waiting = Vec::new();
    let mut incomplete = false;
    let mut own: Vec<String> = Vec::new(); // the zips the descriptions name: the games' own,
    let mut shared: Vec<String> = Vec::new(); // and those with a single file for a game (the I/O boards')
    for d in &descs {
        let game = d.file_stem().unwrap().to_string_lossy().into_owned();
        let desc = match rom::read_desc(d) {
            Ok(x) => x,
            Err(e) => {
                out(&format!("{game}.m1g: {e}"));
                continue;
            }
        };
        let needed = desc.needed();
        let of_zip = |v: &[u32], z: &str| v.iter().filter(|x| desc.name_zip(**x).1 == z).copied().collect::<Vec<u32>>();
        for c in &needed {
            let z = desc.name_zip(*c).1;
            if z == "?" || own.contains(&z) {
                continue;
            }
            if of_zip(&needed, &z).len() > 1 {
                shared.retain(|s| *s != z);
                own.push(z);
            } else if !shared.contains(&z) {
                shared.push(z);
            }
        }
        let path = dir.join(format!("{game}.bin"));
        match rom::build(&desc, &src) {
            Err(e) => out(&format!("{}: FAILED: {e}", desc.title)),
            // (the ROM sets are gone from the card, but an image of the older form is there: it has all that is needed)
            Ok(Built::Missing(_)) if desc.packed && rom::plain_file(&path).is_some() => {
                shrink(&desc.title, &path, &rom::pack(&rom::plain_file(&path).unwrap()), out);
                saves(root, &desc, out);
            }
            Ok(Built::Missing(m)) => {
                // a zip of which nothing was found is named as a whole, single files by name
                incomplete = true;
                let mut miss: Vec<u32> = m.iter().map(|x| x.0).collect();
                miss.sort();
                miss.dedup();
                out(&format!("{}: NOT built, {} ROM file(s) not found:", desc.title, miss.len()));
                let mut seen: Vec<String> = Vec::new();
                for c in &miss {
                    let z = desc.name_zip(*c).1;
                    if seen.contains(&z) {
                        continue;
                    }
                    seen.push(z.clone());
                    let (all, gone) = (of_zip(&needed, &z), of_zip(&miss, &z));
                    if gone.len() == all.len() && gone.len() > 1 && z != "?" {
                        out(&format!("    all {} files of {z}", gone.len()));
                    } else {
                        for g in gone {
                            out(&format!("    {}  (CRC {g:08x}, normally in {z})", desc.name_zip(g).0));
                        }
                    }
                }
            }
            Ok(Built::Image(plain)) => {
                let older = desc.packed && rom::same_file(&path, &plain) == Some(true);
                let img = if desc.packed { rom::pack(&plain) } else { plain };
                match rom::same_file(&path, &img) {
                    _ if older => shrink(&desc.title, &path, &img, out),
                    Some(true) => out(&format!("{}: {game}.bin is already there and right", desc.title)),
                    Some(false) => waiting.push((desc.title.clone(), path, img)),
                    None => write(&desc.title, &path, &img, out),
                }
                // (whichever image is kept, the game can be played: it needs its save files)
                saves(root, &desc, out);
            }
        }
    }
    if incomplete {
        own.extend(shared);
        help(&own, out);
    }
    if waiting.is_empty() {
        return (None, Reply::Exit);
    }
    let names: Vec<String> = waiting.iter().map(|w| w.1.file_name().unwrap().to_string_lossy().into_owned()).collect();
    let query = format!("On the card but different from what your ROM sets give: {}. Replace?", names.join(", "));
    (Some(Pending { waiting }), Reply::Choice { name: "replace".into(), query, choices: vec![REPLACE.into(), KEEP.into()] })
}

/// the user's answer to the question about differing images (None: the host ended the plugin)
pub fn answer(p: Pending, value: Option<&str>, out: &mut dyn FnMut(&str)) -> Reply {
    for (title, path, img) in &p.waiting {
        if value == Some(REPLACE) {
            write(title, path, img, out);
        } else {
            out(&format!("{title}: {} kept as it is", path.file_name().unwrap().to_string_lossy()));
        }
    }
    Reply::Exit
}
