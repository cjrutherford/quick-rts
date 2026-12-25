//! Drift guard between the two engine bindings.
//!
//! The desktop surface (`src/api.rs`, consumed through flutter_rust_bridge) and
//! the browser surface (`src/web_api.rs`, consumed through wasm-bindgen) expose
//! the same engine. Nothing forces them to stay in step: a function added to one
//! and not the other compiles cleanly and fails only at runtime, in a browser,
//! where `flutter test` cannot reach it.
//!
//! This test compares the three representations statically. It is a lint, not a
//! proof — it cannot check types or arity — but it catches the common failure:
//! an operation that exists on one side only, or a facade export that Dart never
//! calls.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    // CARGO_MANIFEST_DIR is <repo>/native
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("native crate must live under the repository root")
        .to_path_buf()
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("reading {}: {e}", path.display()))
}

/// `snake_case` -> `camelCase`, matching how wasm-bindgen and FRB both derive
/// their exported names.
fn camel_case(snake: &str) -> String {
    let mut out = String::with_capacity(snake.len());
    let mut upper_next = false;
    for ch in snake.chars() {
        if ch == '_' {
            upper_next = true;
            continue;
        }
        if upper_next {
            out.extend(ch.to_uppercase());
            upper_next = false;
        } else {
            out.push(ch);
        }
    }
    out
}

/// Public functions declared in `api.rs` (the FRB surface).
fn frb_surface() -> BTreeSet<String> {
    let src = read(&repo_root().join("native/src/api.rs"));
    let mut names = BTreeSet::new();
    for line in src.lines() {
        let line = line.trim();
        let rest = match line.strip_prefix("pub fn ") {
            Some(r) => Some(r),
            None => line.strip_prefix("pub async fn "),
        };
        let Some(rest) = rest else { continue };
        let name: String = rest
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        if !name.is_empty() {
            names.insert(camel_case(&name));
        }
    }
    names
}

/// Names the facade actually exports, from its `#[wasm_bindgen(js_name = ...)]`
/// attributes. A bare `#[wasm_bindgen]` exports the Rust name verbatim, so those
/// are collected too.
fn facade_surface() -> BTreeSet<String> {
    let src = read(&repo_root().join("native/src/web_api.rs"));
    let mut names = BTreeSet::new();

    for line in src.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("js_name = ") {
            let name = rest.trim_end_matches(")]").trim_matches('"').to_string();
            if !name.is_empty() {
                names.insert(name);
            }
            continue;
        }
        // A bare attribute exports the following declaration's own name.
        if line == "#[wasm_bindgen]" {
            continue;
        }
        if let Some(rest) = line
            .strip_prefix("pub fn ")
            .or_else(|| line.strip_prefix("pub async fn "))
        {
            let name: String = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            if !name.is_empty() {
                names.insert(camel_case(&name));
            }
        }
    }
    names
}

/// Engine export names the Dart binding actually invokes.
///
/// Scans the whole file rather than line by line, and tolerates any whitespace
/// between the call and its name. A line-based scan silently misses a call whose
/// name wraps onto the next line, which would make this guard depend on how the
/// Dart happens to be formatted: a harmless reformat would fail the build, or a
/// genuinely dead export would slip past.
fn dart_invocations() -> BTreeSet<String> {
    let src = read(&repo_root().join("app/lib/src/engine/web_engine_web.dart"));
    let mut names = BTreeSet::new();

    let mut cursor = 0usize;
    // Take whichever opener comes first. Preferring one pattern with `or_else`
    // would skip every other site of the second, because a later match of the
    // first still wins.
    //
    // `_callAsync<` is the browser facade's third call form, for wasm exports
    // that return a Promise -- the renderer construction and readback. Added
    // when the one-renderer spike needed it; without it an async export looked
    // uncalled, and the guard would have pushed the next person to either delete
    // the call or add a suppression rather than fix the detector.
    // `_bytesCall(` is here because of the byte-array path:
    // `_callAsync<Uint8List>` ends in `dartify() as Uint8List`, and `dartify` on a
    // JS typed array yields the interop `JSUint8Array`, not a `Uint8List`, so frame
    // reads convert explicitly instead.
    // DOM canvas handles go straight to the JS Promise without dartify().
    while let Some(rel) = [
        "_call<",
        "_callAsync<",
        "_invoke(",
        "_bytesCall(",
        ".callMethod<JSPromise<",
    ]
    .iter()
    .filter_map(|p| src[cursor..].find(p).map(|i| (i, p)))
    .min_by_key(|(i, _)| *i)
    .map(|(i, _)| i)
    {
        let start = cursor + rel;
        // A hit with no following quote is the helper's own declaration rather
        // than a call site; step over it instead of ending the scan.
        if let Some(quote_at) = src[start..].find('\'') {
            let name: String = src[start + quote_at + 1..]
                .chars()
                .take_while(|c| *c != '\'')
                .collect();
            // Export names are identifiers. Anything else came from a string
            // that merely happens to sit inside the helper's body, such as its
            // own error message.
            let looks_like_export = !name.is_empty()
                && name.starts_with(|c: char| c.is_ascii_lowercase())
                && name.chars().all(|c| c.is_ascii_alphanumeric());
            if looks_like_export {
                names.insert(name);
            }
        }
        cursor = start + 1;
    }
    names
}

/// FRB operations the facade deliberately exposes under a different name.
const RENAMED_IN_FACADE: &[(&str, &str)] = &[
    // ~20 units with 14 fields each: cheaper to build once as JSON in Rust than
    // to marshal field by field through JS interop.
    ("getUnitList", "getUnitListJson"),
    // A u64 does not survive a JS double, so the checksum crosses as hex.
    ("getSimulationChecksum", "getSimulationChecksumHex"),
    // Slice 4 economy reads: the facade builds these in Rust and hands over one
    // JSON string rather than marshalling a Vec of records field by field.
    // Same reason as getUnitList above.
    ("getSupplyState", "getSupplyStateJson"),
    ("getProductionOptions", "getProductionOptionsJson"),
    ("getBuildings", "getBuildingsJson"),
    ("checkStructurePlacement", "checkStructurePlacementJson"),
    ("getBuildableStructures", "getBuildableStructuresJson"),
    // Slice 5 camera reads come back as one JSON object rather than a record:
    // the web path returns strings wholesale, so keeping one shape avoids a
    // target-specific branch in the Dart wrapper.
    ("getCamera", "getCameraJson"),
];

/// Facade exports the Dart binding answers locally rather than calling.
/// The browser has no WGPU renderer, so there is no texture to share and no
/// framebuffer to read back. They exist so the `RustLibApi` contract holds on
/// both targets.
/// Exports that exist for the browser verification harness rather than for Dart.
///
/// `spikeBench` and `spikeSurface` are driven straight off
/// `window.__quickRtsEngine` by `tools/verify_web.mjs`, which measures the web
/// frame budget for the readback and zero-copy paths. They are measurement tools
/// for the one-renderer migration, not part of the app's surface, so there is
/// nothing for the Dart facade to call.
const ANSWERED_IN_DART: &[&str] = &[
    // A GL texture id has no meaning in a browser, and `renderFrame` has never
    // done anything on either target. Both exist so the generated
    // `RustLibApi` contract is satisfied on both platforms.
    "getTextureId",
    "renderFrame",
    // `renderFrameToBytes` is still an empty stub because a browser cannot block
    // on the GPU. Dart reads frames through `renderFrameToBytesAsync` instead, so
    // this one is genuinely never called.
    "renderFrameToBytes",
    // Measurement tools for the one-renderer migration, driven straight off
    // `window.__quickRtsEngine` by `tools/verify_web.mjs`.
    "spikeBench",
    "spikeSurface",
    // Read by tools/capture_screenshots.mjs and tools/verify_web.mjs, not by Dart:
    // it is the harnesses' signal that the app pulled a frame.
    "frameDrawnCount",
];

/// FRB-side names that are deliberately renamed by the facade.
fn renamed_from() -> BTreeSet<String> {
    RENAMED_IN_FACADE
        .iter()
        .map(|(from, _)| from.to_string())
        .collect()
}

/// Facade-side names those operations are exposed under.
fn renamed_to() -> BTreeSet<String> {
    RENAMED_IN_FACADE
        .iter()
        .map(|(_, to)| to.to_string())
        .collect()
}

#[test]
fn facade_covers_every_frb_operation() {
    let frb = frb_surface();
    let facade = facade_surface();
    // Filter the FRB names against the *source* side of each rename: these are
    // the names expected to be absent from the facade verbatim.
    let renamed = renamed_from();

    assert!(
        !frb.is_empty(),
        "failed to parse api.rs; this guard would pass vacuously"
    );
    assert!(
        !facade.is_empty(),
        "failed to parse web_api.rs; this guard would pass vacuously"
    );

    let missing: Vec<&String> = frb
        .difference(&facade)
        .filter(|n| !renamed.contains(*n))
        .collect();
    assert!(
        missing.is_empty(),
        "operations in native/src/api.rs with no wasm-bindgen export in \
         native/src/web_api.rs: {missing:?}\n\
         Add a matching `#[wasm_bindgen(js_name = ...)]` wrapper, add it to \
         RENAMED_IN_FACADE if it is deliberately named differently, or document \
         why the browser does not need it."
    );

    for (from, _) in RENAMED_IN_FACADE {
        assert!(
            frb.contains(*from),
            "RENAMED_IN_FACADE lists {from:?}, which is not an api.rs operation"
        );
    }

    for (from, to) in RENAMED_IN_FACADE {
        assert!(
            facade.contains(*to),
            "RENAMED_IN_FACADE maps {from:?} -> {to:?}, but web_api.rs exports no {to:?}"
        );
    }
}

#[test]
fn dart_invocates_every_facade_export() {
    let facade = facade_surface();
    let dart = dart_invocations();

    assert!(
        !facade.is_empty(),
        "failed to parse web_api.rs; this guard would pass vacuously"
    );
    assert!(
        !dart.is_empty(),
        "failed to parse web_engine_web.dart; this guard would pass vacuously"
    );

    let mut unexpected: Vec<&String> = facade
        .difference(&dart)
        .filter(|n| !ANSWERED_IN_DART.contains(&n.as_str()))
        .collect();
    // Renamed exports are invoked by their facade name, which is what Dart uses.
    let renamed = renamed_to();
    unexpected.retain(|n| !renamed.contains(*n));

    assert!(
        unexpected.is_empty(),
        "wasm-bindgen exports that the Dart binding never calls: {unexpected:?}. \
         Either call them, remove the export, or list them in ANSWERED_IN_DART."
    );

    let unknown: Vec<&String> = dart.difference(&facade).collect();
    assert!(
        unknown.is_empty(),
        "Dart calls engine exports that web_api.rs does not define: {unknown:?}. \
         The browser build will throw at the call site."
    );
}
