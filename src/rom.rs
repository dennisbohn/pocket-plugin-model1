// SPDX-License-Identifier: GPL-3.0-or-later
//! The image of a game: the core's memory from 0 to 2BF_FFFF as it must be when the game starts, put together from
//! the files of MAME sets as the game's description (.m1g, tools/gamefile.py of the core's project) says. This is
//! tools/build_roms.py of that project in Rust; both must write the same bytes.

use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

pub const SIZE: usize = 0x2C0_0000;
const F_OPT: u32 = 1;
const F_ZERO: u32 = 2;
const F_FF: u32 = 4;

/// One entry of a description: eight little-endian words.
pub struct Entry {
    pub crc: u32,
    pub dest: usize,
    pub mode: u32,
    pub off: usize,
    pub len: usize,
    pub slot: u32,
    pub flags: u32,
}

pub struct Desc {
    pub entries: Vec<Entry>,
    pub names: HashMap<u32, String>,
    pub title: String,
    /// other CRCs that are taken as a file too (another dump of the same chip)
    pub alts: HashMap<u32, Vec<u32>>,
    /// the game's save files (name, size): core 1.0.0 saves only into files that exist, so they are made
    /// before the game is first played (lines "savefile=<size> <name>" of the description)
    pub saves: Vec<(String, usize)>,
    /// the core this description came with takes the packed form of an image (line "image=packed"; see `pack`)
    pub packed: bool,
}

fn word(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// A description: "M1G2", the number of entries, the configuration, the entries; behind them (after patches'
/// bytes) the text "\nM1GN\n" with "game=<title>" and a line "<crc> <name>" for every file.
pub fn read_desc(path: &Path) -> Result<Desc, String> {
    let raw = std::fs::read(path).map_err(|e| e.to_string())?;
    if raw.len() < 12 || &raw[..4] != b"M1G2" {
        return Err("not a game description".into());
    }
    let n = word(&raw, 4).unwrap() as usize;
    let mut entries = Vec::new();
    for k in 0..n {
        let at = 12 + 32 * k;
        let w = |i: usize| word(&raw, at + 4 * i).ok_or_else(|| "the description is cut off".to_string());
        entries.push(Entry {
            crc: w(0)?,
            dest: w(1)? as usize,
            mode: w(2)?,
            off: w(3)? as usize,
            len: w(4)? as usize,
            slot: w(5)?,
            flags: w(6)?,
        });
    }
    let mut names = HashMap::new();
    let mut alts: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut saves = Vec::new();
    let mut packed = false;
    let mut title = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let mark = b"\nM1GN\n";
    if let Some(p) = raw.windows(mark.len()).position(|w| w == mark) {
        for line in String::from_utf8_lossy(&raw[p + mark.len()..]).split('\n') {
            if let Some(t) = line.strip_prefix("game=") {
                if !t.is_empty() {
                    title = t.to_string();
                }
            } else if let Some(t) = line.strip_prefix("savefile=") {
                // a plain file name (no folder) and at most 1 MB, or the line is ignored
                if let Some((size, name)) = t.split_once(' ') {
                    let ok = !name.is_empty() && !name.contains(['/', '\\', ':']) && !name.starts_with('.');
                    if let (true, Ok(n)) = (ok, size.parse::<usize>()) {
                        if n > 0 && n <= 1 << 20 {
                            saves.push((name.to_string(), n));
                        }
                    }
                }
            } else if line == "image=packed" {
                packed = true;
            } else if line.starts_with("alt ") && line.len() == 21 {
                if let (Ok(c), Ok(o)) = (u32::from_str_radix(&line[4..12], 16), u32::from_str_radix(&line[13..21], 16)) {
                    alts.entry(c).or_default().push(o);
                }
            } else if line.len() > 9 && line.as_bytes()[8] == b' ' {
                if let Ok(c) = u32::from_str_radix(&line[..8], 16) {
                    names.insert(c, line[9..].to_string());
                }
            }
        }
    }
    Ok(Desc { entries, names, title, alts, saves, packed })
}

impl Desc {
    /// the CRCs of the files the game cannot do without (each once)
    pub fn needed(&self) -> Vec<u32> {
        let mut v: Vec<u32> = self
            .entries
            .iter()
            .filter(|e| e.flags & (F_ZERO | F_FF | F_OPT) == 0)
            .map(|e| e.crc)
            .collect();
        v.sort();
        v.dedup();
        v
    }

    /// a file's name and the MAME zip it is normally in ("?" where the description does not say)
    pub fn name_zip(&self, crc: u32) -> (String, String) {
        let n = self.names.get(&crc).map(|s| s.as_str()).unwrap_or("?");
        match n.find("  (MAME: ") {
            Some(p) => (n[..p].to_string(), n[p + 9..].trim_end_matches(')').to_string()),
            None => (n.to_string(), "?".to_string()),
        }
    }
}

/// Every file of the zips of a folder, by its CRC-32 (from the zips' directories: nothing is unpacked here).
pub struct Sources {
    where_: HashMap<u32, (PathBuf, usize)>,
    pub unreadable: Vec<String>,
}

impl Sources {
    pub fn scan(dir: &Path) -> std::io::Result<Sources> {
        let mut s = Sources { where_: HashMap::new(), unreadable: Vec::new() };
        let mut zips: Vec<PathBuf> = std::fs::read_dir(dir)?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_file() && p.extension().map(|x| x.eq_ignore_ascii_case("zip")).unwrap_or(false))
            .collect();
        zips.sort();
        for z in zips {
            let name = z.file_name().unwrap().to_string_lossy().into_owned();
            let Ok(f) = File::open(&z) else {
                s.unreadable.push(name);
                continue;
            };
            let Ok(mut a) = zip::ZipArchive::new(f) else {
                s.unreadable.push(name);
                continue;
            };
            for i in 0..a.len() {
                if let Ok(e) = a.by_index_raw(i) {
                    if !e.is_dir() {
                        s.where_.entry(e.crc32()).or_insert((z.clone(), i));
                    }
                }
            }
        }
        Ok(s)
    }

    pub fn count(&self) -> usize {
        self.where_.len()
    }

    /// the file with this CRC-32, unpacked (the zip crate checks the CRC at the end of the read)
    pub fn get(&self, crc: u32) -> Option<Result<Vec<u8>, String>> {
        let (path, index) = self.where_.get(&crc)?;
        let read = || -> Result<Vec<u8>, String> {
            let mut a = zip::ZipArchive::new(File::open(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
            let mut e = a.by_index(*index).map_err(|e| e.to_string())?;
            let mut d = Vec::with_capacity(e.size() as usize);
            e.read_to_end(&mut d).map_err(|e| e.to_string())?;
            Ok(d)
        };
        Some(read().map_err(|e| format!("{}: {e}", path.file_name().unwrap().to_string_lossy())))
    }
}

/// what the core's loader does with the bytes of a file: units of 1 << u bytes, one every 1 << s bytes
fn spread(img: &mut [u8], dest: usize, mode: u32, data: &[u8]) -> Result<(), ()> {
    let (u, s) = ((mode & 3) as usize, (mode >> 2 & 3) as usize);
    if u == s {
        img.get_mut(dest..dest + data.len()).ok_or(())?.copy_from_slice(data);
        return Ok(());
    }
    let (unit, step) = (1usize << u, 1usize << s);
    let n = data.len() >> u;
    if n > 0 && dest + (n - 1) * step + unit > img.len() {
        return Err(());
    }
    for k in 0..n {
        img[dest + k * step..dest + k * step + unit].copy_from_slice(&data[k * unit..k * unit + unit]);
    }
    Ok(())
}

pub enum Built {
    Image(Vec<u8>),
    /// (CRC, name) of the files that were not found
    Missing(Vec<(u32, String)>),
}

pub fn build(d: &Desc, src: &Sources) -> Result<Built, String> {
    let mut img = vec![0xFFu8; SIZE];
    let mut missing = Vec::new();
    for e in &d.entries {
        let data: Vec<u8> = if e.flags & (F_ZERO | F_FF) != 0 {
            vec![if e.flags & F_FF != 0 { 0xFF } else { 0 }; e.len]
        } else {
            let found = src.get(e.crc).or_else(|| d.alts.get(&e.crc).and_then(|v| v.iter().find_map(|o| src.get(*o))));
            match found {
                None => {
                    if e.flags & F_OPT == 0 {
                        missing.push((e.crc, d.names.get(&e.crc).cloned().unwrap_or_else(|| "?".into())));
                    }
                    continue;
                }
                Some(Err(m)) => return Err(m),
                Some(Ok(f)) => {
                    let from = e.off.min(f.len());
                    let to = if e.len != 0 { (e.off + e.len).min(f.len()) } else { f.len() };
                    f[from..to].to_vec()
                }
            }
        };
        spread(&mut img, e.dest, e.mode, &data).map_err(|_| "a file reaches beyond the image".to_string())?;
    }
    Ok(if missing.is_empty() { Built::Image(img) } else { Built::Missing(missing) })
}

const PAGE: usize = 0x1_0000;
const P_SAVE: usize = 0x040; // pages of the memory: the backup RAM (the .sav's), which the core never takes from an image,
const P_IO: usize = 0x140; // and the I/O board's (settings, rules), which it never fills

/// The image without its filling, as the core's rtl/m1/m1_image.sv takes it (tools/build_roms.py, pack): a head page
/// ("M1PK", version, number of pages that follow; from byte 1000h on 1,024 words: bits 9-0 of word k the memory page of
/// the file's page k, bits 11-10 of word p what fills the memory's page p: 0 nothing, 1 zeros, 2 FF) and the pages that
/// are not all 00 or all FF.
pub fn pack(img: &[u8]) -> Vec<u8> {
    let mut table = [0u32; 1024];
    let mut out = vec![0u8; PAGE];
    let mut n = 0;
    for (p, data) in img.chunks(PAGE).enumerate() {
        if p == P_SAVE {
            continue;
        }
        let fill = match data[0] {
            _ if p == P_IO => 0,
            0x00 if data.iter().all(|b| *b == 0) => 1,
            0xFF if data.iter().all(|b| *b == 0xFF) => 2,
            _ => 0,
        };
        if fill != 0 {
            table[p] |= fill << 10;
        } else {
            n += 1;
            table[n] |= p as u32;
            out.extend_from_slice(data);
        }
    }
    out[..4].copy_from_slice(b"M1PK");
    out[4..8].copy_from_slice(&1u32.to_le_bytes());
    out[8..12].copy_from_slice(&(n as u32).to_le_bytes());
    for (k, w) in table.iter().enumerate() {
        out[0x1000 + 4 * k..0x1004 + 4 * k].copy_from_slice(&w.to_le_bytes());
    }
    out
}

/// the plain image that is there already, where there is one (told by its size, which no packed file has)
pub fn plain_file(path: &Path) -> Option<Vec<u8>> {
    if std::fs::metadata(path).ok()?.len() != SIZE as u64 {
        return None;
    }
    std::fs::read(path).ok().filter(|d| d.len() == SIZE && &d[..4] != b"M1PK")
}

/// CRC-32 (the zips' own), for the message about a written image
pub fn crc32(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (i, t) in table.iter_mut().enumerate() {
        let mut c = i as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
        *t = c;
    }
    !data.iter().fold(!0u32, |c, b| table[((c ^ *b as u32) & 0xFF) as usize] ^ (c >> 8))
}

/// is the file there with exactly these bytes? (None: not there)
pub fn same_file(path: &Path, data: &[u8]) -> Option<bool> {
    let mut f = File::open(path).ok()?;
    if f.metadata().ok()?.len() != data.len() as u64 {
        return Some(false);
    }
    let mut buf = vec![0u8; 1 << 20];
    let mut at = 0;
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            return Some(at == data.len());
        }
        if at + n > data.len() || buf[..n] != data[at..at + n] {
            return Some(false);
        }
        at += n;
    }
}

/// the image into a ".tmp" beside its place, then renamed: the .bin is never half written
/// An empty save (all FF, as an erased EEPROM and MAME's blank battery RAM), only where there is none: an existing
/// file is never touched. Ok(true): made now.
pub fn create_save(path: &Path, size: usize) -> Result<bool, String> {
    if path.exists() {
        return Ok(false);
    }
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, vec![0xFFu8; size]).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())?;
    Ok(true)
}

pub fn write_image(path: &Path, data: &[u8]) -> Result<(), String> {
    let tmp = path.with_extension("bin.tmp");
    std::fs::write(&tmp, data).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(path);
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}
