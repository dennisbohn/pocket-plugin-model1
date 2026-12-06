// SPDX-License-Identifier: GPL-3.0-or-later
//! The plugin's work from a command line, for testing without Pocket Sync or pupdate:
//!     model1-roms <SD card root> [replace]
//! (the folder that has Assets/segamodel1/common; "replace" answers the question about differing images with yes)
#[cfg(not(target_arch = "wasm32"))]
fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("usage: model1-roms <SD card root> [replace]");
        std::process::exit(2);
    }
    let root = std::path::Path::new(&args[1]);
    let (pending, _) = plugin::flow::start(root, &mut |m| println!("{m}"));
    if let Some(p) = pending {
        let value = if args.len() > 2 && args[2] == "replace" { plugin::flow::REPLACE } else { plugin::flow::KEEP };
        plugin::flow::answer(p, Some(value), &mut |m| println!("{m}"));
    }
}

#[cfg(target_arch = "wasm32")]
fn main() {}
