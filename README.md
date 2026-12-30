# Sega Model 1 ROMs: a plugin for pupdate and Pocket Sync

This plugin builds the game files for the Sega Model 1 core for the Analogue Pocket (`Chainy.Model1`) from your own
MAME ROM sets. It is a [pocket-plugin](https://github.com/openfpga-library/pocket-plugin), so it runs in
[pupdate](https://github.com/mattpannella/pupdate) and in Pocket Sync.

It contains no ROM data and makes no network requests. The core: <https://github.com/dennisbohn/openfpga-model1>

## Installing the plugin

- **pupdate:** Plugins → Install from GitHub..., then enter `dennisbohn/pocket-plugin-model1`.
- **Pocket Sync:** Plugins → Add Plugin, then enter `https://github.com/dennisbohn/pocket-plugin-model1`.

Both apps fetch the latest release and keep the plugin up to date.

## Using it

1. Install the core first. Its release puts a small description of every game (`<game>.m1g`) into
   `Assets/segamodel1/common/`; the plugin reads what each game needs from these files.
2. Copy your MAME ZIPs to `Assets/segamodel1/common/` on the SD card:

   | Game | MAME set | Also needed |
   |---|---|---|
   | Virtua Racing | `vr.zip` | `model1io.zip` |
   | Virtua Formula | `vformula.zip` | `vr.zip`, `model1io.zip` |
   | Virtua Fighter | `vf.zip` | `model1io.zip` |
   | Star Wars Arcade | `swa.zip` | `model1io.zip` |
   | Wing War | `wingwar.zip` | `model1io2.zip` |

3. Run the plugin. It writes `<game>.bin` (21 to 28 MB; 44 MB with core 1.0.0) for every game whose files are all there.

After an update of the core from 1.0.0, run the plugin once more: it makes the game files that are there already
smaller, so that they load faster. The MAME ZIPs are not needed for this.

How it works:

- It finds every file by its CRC in any ZIP in that folder. Merged, split and non-merged sets all work, and file
  names do not matter.
- It never writes an incomplete file. If something is missing, it names the file, its CRC and the ZIP it normally
  comes in.
- If a `<game>.bin` on the card differs from what your sets give, it asks before replacing it. The same contents in
  the older, larger form are replaced without asking.
- Which form a game's file gets depends on the core on the card, so the plugin works with every version of it.
- It writes nothing but `<game>.bin` files in `Assets/segamodel1/common/`, and a game's empty save files in
  `Saves/segamodel1/common/` where there are none yet (core 1.0.0 needs them to save; newer cores have them made).
  Existing saves are never touched.

## Command line

The same logic as a command-line program, for testing without pupdate or Pocket Sync:

```
cargo build --release
target/release/model1-roms <SD card root> [replace]
```

`<SD card root>` is the folder that contains `Assets/segamodel1/common`. With `replace`, differing files are replaced
without asking.

## Building the plugin

Requires Rust (stable) with the `wasm32-wasip1` target:

```
rustup target add wasm32-wasip1
cargo build --release --target wasm32-wasip1
python tools/notices.py
```

This gives `target/wasm32-wasip1/release/plugin.wasm` and `dist/THIRD_PARTY_NOTICES.txt`. A release contains
`plugin.wasm`, `plugin.json` and `THIRD_PARTY_NOTICES.txt`; the hosts download the first two by name. The release
title and its tag are the version (for example `v1.0.0`).

## Credits

- [pocket-plugin](https://github.com/openfpga-library/pocket-plugin) by openfpga-library: the plugin interface
  this plugin is built on
- [Extism](https://extism.org/): the plugin runtime of the hosts and its Rust PDK
- mmnbass, [pocket-plugin-System32](https://github.com/mmnbass/pocket-plugin-System32) (GPL-3.0-or-later): the
  idea of building a core's ROM files from MAME sets with a plugin, and the code this plugin started from - the
  connection to the hosts (`src/lib.rs`) and the frame of `src/flow.rs` are adapted from it
- Written with Claude (Anthropic)

## License

GPL-3.0-or-later (see `LICENSE`). `plugin.wasm` contains Rust crates under their own licences (MIT, Apache-2.0,
BSD-3-Clause and others); `THIRD_PARTY_NOTICES.txt` lists them with their licence texts.
