// SPDX-License-Identifier: GPL-3.0-or-later
//! Based on src/lib.rs of mmnbass's pocket-plugin-System32 (https://github.com/mmnbass/pocket-plugin-System32,
//! GPL-3.0-or-later), adapted for the Model 1 core in November 2026.
//!
//! pocket-plugin (https://github.com/openfpga-library/pocket-plugin) for pupdate and Pocket Sync: builds the ROM
//! images of the Sega Model 1 core (Chainy.Model1) from the user's own MAME ROM sets in Assets/segamodel1/common on
//! the SD card. The plugin holds no ROM data and no table of a game: what a game needs is in the descriptions
//! (*.m1g) that come with the core. It makes no network requests (plugin.json allows no hosts).

pub mod flow;
pub mod rom;

#[cfg(target_arch = "wasm32")]
mod plugin {
    use crate::flow::{self, Pending, Reply};
    use extism_pdk::*;
    use serde::{Deserialize, Serialize};
    use std::path::Path;
    use std::sync::Mutex;

    // the message types of pocket-plugin (serde's externally tagged JSON)
    #[derive(Clone, Serialize, ToBytes)]
    #[encoding(Json)]
    pub enum PluginMessage {
        Choice { name: String, query: String, choices: Vec<String> },
        Exit,
    }

    #[derive(Deserialize)]
    struct Answer {
        #[allow(dead_code)]
        name: String,
        value: String,
    }

    /// the host's message: {"Answer": {"name": .., "value": ..}}; anything else (Kill) ends the plugin
    fn parse(input: &str) -> Option<Answer> {
        let v: serde_json::Value = serde_json::from_str(input).ok()?;
        serde_json::from_value(v.get("Answer")?.clone()).ok()
    }

    #[host_fn]
    unsafe extern "ExtismHost" {
        fn print_msg(message: &str) -> ();
    }

    fn println(msg: &str) {
        unsafe {
            let _ = print_msg(&format!("{msg}\n"));
        }
    }

    static PENDING: Mutex<Option<Pending>> = Mutex::new(None);

    fn to_message(r: Reply) -> PluginMessage {
        match r {
            Reply::Choice { name, query, choices } => PluginMessage::Choice { name, query, choices },
            Reply::Exit => PluginMessage::Exit,
        }
    }

    #[plugin_fn]
    pub fn start() -> FnResult<PluginMessage> {
        let (pending, reply) = flow::start(Path::new("pocket"), &mut |m| println(m));
        *PENDING.lock().unwrap() = pending;
        Ok(to_message(reply))
    }

    #[plugin_fn]
    pub fn handle_response(input: String) -> FnResult<PluginMessage> {
        let Some(p) = PENDING.lock().unwrap().take() else { return Ok(PluginMessage::Exit) };
        let a = parse(&input);
        let reply = flow::answer(p, a.as_ref().map(|a| a.value.as_str()), &mut |m| println(m));
        Ok(to_message(reply))
    }
}
