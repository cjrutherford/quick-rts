//! Migration helper for `./rts migrate`.
//!
//! Exists so the migration rules live in exactly one place. If the Go CLI
//! reimplemented them it would eventually disagree with the loader, and then it
//! would happily rewrite project files the game can no longer read.
//!
//! Protocol, chosen to be awkward to misuse:
//!
//! ```text
//! rts-migrate <path>   # payload on stdin, JSON reply on stdout
//! ```
//!
//! The reply is `{"ok":true,"data":"..."}` or `{"ok":false,"error":"..."}`.
//! A non-zero exit means the input could not be read at all; a migration that
//! legitimately fails exits zero with `ok:false`, because "this file needs
//! migrating and cannot" is a normal outcome, not a crash.

use std::io::Read;

use native::migrations::{self, MigrationError};

fn reply(result: Result<String, MigrationError>, path: &str) {
    migrations::report(&result, path);
    let body = match result {
        Ok(data) => serde_json::json!({ "ok": true, "data": data }),
        Err(e) => serde_json::json!({ "ok": false, "error": e.to_string() }),
    };
    println!("{body}");
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let Some(path) = args.get(1) else {
        eprintln!("usage: rts-migrate <path>");
        std::process::exit(2);
    };

    let mut payload = String::new();
    if let Err(e) = std::io::stdin().read_to_string(&mut payload) {
        eprintln!("could not read stdin: {e}");
        std::process::exit(2);
    }

    reply(migrations::migrate_auto(&payload, path), path);
}
