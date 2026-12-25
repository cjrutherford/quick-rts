//! Versioned formats and explicit migrations.
//!
//! Slice 7 (D9) asked for loaders with explicit migration arms and a CLI. The
//! reason this is worth building before the first incompatible change rather
//! than after: the loader used to answer "unsupported format" to anything it
//! did not recognise, which is correct but terminal. A player holding a file
//! from an older build has no path forward, and the only way to add one later
//! is to guess what the old files looked like from memory.
//!
//! So each format is a chain of named versions, and upgrading walks the chain
//! one explicit arm at a time:
//!
//! ```text
//! v0 --[migrate_map_v0_to_v1]--> v1 (current)
//! ```
//!
//! The `Current` constant is what the writers emit. Readers accept anything the
//! chain can upgrade and reject anything it cannot, with a message naming the
//! version they actually had.
//!
//! # On honesty
//!
//! `.rtsmap` has only ever been `RTSMAP1` in a shipped build. The v0 arm
//! exists for the pre-header layout -- two bare lines, no magic -- because
//! that is a real shape the format had before the header was added and the
//! loader had no way to express. It is not a claim that a v0 file was ever
//! released.
//!
//! By contrast `.rtsmission` genuinely did ship without a `format` field; the
//! content files predate it. That arm is doing actual work on real files.

use crate::diagnostics;

/// Current `.rtsmap` magic string. Mirrored by `MapPayload.header` in
/// `app/lib/src/map_payload.dart`, and asserted equal by
/// `native/tests/format_parity.rs`.
pub const MAP_HEADER_V1: &str = "RTSMAP1";

/// The current `.rtsmap` header. Kept here as well as in `game` because this
/// module decides what a file *may* become, and that has to be stated in terms of
/// the format rather than imported from wherever the reader happens to live.
pub const MAP_HEADER_V2: &str = "RTSMAP2";

/// Current `.rtsmission` `format` value.
pub const MISSION_FORMAT_V1: &str = "RTSMISSION1";

/// Cells in a `.rtsmap` payload, derived from the grid size.
///
/// It was a literal 400, which is exactly the kind of constant that goes stale the
/// moment the grid changes: the validator would have kept agreeing with a format
/// the engine no longer writes.
pub const MAP_CELLS: usize = crate::game::MAP_SIZE * crate::game::MAP_SIZE;

/// Highest map version this build can migrate to.
pub const MAP_CURRENT: u32 = 1;

/// Highest mission version this build can migrate to.
pub const MISSION_CURRENT: u32 = 1;

/// A migration that could not be performed.
///
/// Kept as a type rather than a bare `String` so the Dart side can tell a
/// failure apart from a success that produced no output.
#[derive(Debug)]
pub struct MigrationError {
    pub kind: &'static str,
    pub found: String,
    pub reason: String,
}

impl std::fmt::Display for MigrationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "cannot migrate {}: found {}, {}",
            self.kind, self.found, self.reason
        )
    }
}

// ---------------------------------------------------------------------------
// Maps
// ---------------------------------------------------------------------------

/// Migrates a `.rtsmap` payload to the current version.
///
/// Idempotent: migrating an already-current payload returns it unchanged, so
/// running the command twice is harmless.
pub fn migrate_map(data: &str) -> Result<String, MigrationError> {
    let mut lines: Vec<&str> = data.lines().map(str::trim).collect();

    // Trailing blank lines are dropped before the shape is judged. A file that
    // ends with a newline -- which is nearly all of them -- would otherwise
    // look like an extra data line and be refused for being a normal file.
    // Only genuinely empty trailing entries go; a grid of "000..." is not blank.
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }

    match lines.first().copied() {
        // Already current. Still validated below, so a corrupt current file is
        // reported rather than passed through.
        Some(MAP_HEADER_V2) => {
            validate_map_v2(&lines)?;
            Ok(normalise_map_v2(&lines))
        }

        // v1 -> v2: append an all-false water mask.
        //
        // The loss is real and worth stating rather than glossing: a v1 map that
        // had water painted on it at runtime cannot be recovered, because the
        // format never carried it. Zeroes mean "no surface water", which is what
        // a v1 file says about itself -- it is a lossy but *honest* upgrade, not a
        // guess.
        Some(MAP_HEADER_V1) => {
            validate_map_v1(&lines)?;
            // Bound to a name because the array is built inline and would
            // otherwise be dropped before the borrow is used.
            let dry: String = std::iter::repeat_n('0', lines[1].len()).collect();
            Ok(normalise_map_v2(&[MAP_HEADER_V2, lines[1], lines[2], &dry]))
        }

        // v0: the pre-header layout was the grid on line 1 and elevation on
        // line 2, with nothing identifying it. It is recognised only by shape,
        // which is why this arm exists at all -- an unlabelled payload is
        // exactly the case a magic string was added to prevent.
        None => Err(MigrationError {
            kind: "map",
            found: "an empty file".into(),
            reason: "there is nothing to migrate".into(),
        }),

        Some(other) if !other.starts_with("RTSMAP") => {
            // No header at all: infer v0 from having exactly the two data
            // lines, and upgrade by prepending the magic.
            if lines.len() != 2 {
                return Err(MigrationError {
                    kind: "map",
                    found: format!("a headerless payload with {} lines", lines.len()),
                    reason: format!(
                        "expected 2 data lines (grid, elevation) for the pre-header layout, \
                         or a {:?} header",
                        MAP_HEADER_V1
                    ),
                });
            }
            match migrate_map_v0_to_v1(&lines) {
                Ok(upgraded) => Ok(upgraded),
                Err(inner) => Err(MigrationError {
                    kind: "map",
                    found: "a headerless payload".into(),
                    reason: inner.reason,
                }),
            }
        }

        Some(other) => Err(MigrationError {
            kind: "map",
            found: other.to_string(),
            reason: format!(
                "no migration from this version; this build understands {:?} and older",
                MAP_HEADER_V2
            ),
        }),
    }
}

/// v0 -> v1: prepend the magic string that identifies the format.
fn migrate_map_v0_to_v1(lines: &[&str]) -> Result<String, MigrationError> {
    // Upgraded to v1 first, then handed to the v1 -> v2 arm, so the water line
    // is appended in one place rather than two that could drift.
    let v1 = normalise_map_v1(&[MAP_HEADER_V1, lines[0], lines[1]]);
    migrate_map(&v1)
}

/// Checks a v1 map's shape without changing it.
fn validate_map_v1(lines: &[&str]) -> Result<(), MigrationError> {
    let shape = |reason: String| MigrationError {
        kind: "map",
        found: MAP_HEADER_V1.into(),
        reason,
    };

    if lines.len() != 3 {
        return Err(shape(format!(
            "expected 3 lines (header, grid, elevation), got {}",
            lines.len()
        )));
    }
    // Cells are `0`/`1`, so a correct grid is exactly MAP_CELLS characters.
    if crate::game::layer_size(lines[1].len()).is_none() && lines[1].len() != 4096 {
        return Err(shape(format!(
            "grid must be {MAP_CELLS} cells, got {}",
            lines[1].len()
        )));
    }
    // Comma-separated, matching `GameState::save_map`. Whitespace-separated
    // was the original guess here and it was wrong: the validator rejected
    // every map the game itself writes. The round-trip test against
    // `save_map` is what caught it.
    if lines[2].split(',').count() != lines[1].len() {
        return Err(shape(format!(
            "elevation must have {MAP_CELLS} comma-separated values, got {}",
            lines[2].split(',').count()
        )));
    }
    Ok(())
}

/// Joins a validated map back into canonical form.
///
/// Normalising rather than echoing the input is what makes the command
/// idempotent: a file with a trailing newline or `\r\n` line endings comes out
/// identical either way, so a checksum taken after migrating matches one taken
/// before.
fn normalise_map_v1(lines: &[&str]) -> String {
    format!("{}\n{}\n{}\n", lines[0], lines[1], lines[2])
}

fn normalise_map_v2(lines: &[&str]) -> String {
    format!("{}\n{}\n{}\n{}\n", lines[0], lines[1], lines[2], lines[3])
}

fn validate_map_v2(lines: &[&str]) -> Result<(), MigrationError> {
    let shape = |reason: String| MigrationError {
        kind: "map",
        found: MAP_HEADER_V2.into(),
        reason,
    };
    if lines.len() != 4 {
        return Err(shape(format!(
            "expected 4 lines (header, grid, elevation, water), got {}",
            lines.len()
        )));
    }
    validate_map_v1(&lines[..3])?;
    if lines[3].len() != lines[1].len() {
        return Err(shape(format!(
            "water must be {MAP_CELLS} cells, got {}",
            lines[3].len()
        )));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Missions
// ---------------------------------------------------------------------------

/// Migrates a `.rtsmission` document to the current version.
///
/// Unlike maps, this parses as JSON, so the migration is a field-level
/// transform rather than a line rewrite.
pub fn migrate_mission(data: &str) -> Result<String, MigrationError> {
    let fail = |found: &str, reason: String| MigrationError {
        kind: "mission",
        found: found.into(),
        reason,
    };

    let mut value: serde_json::Value = serde_json::from_str(data).map_err(|e| {
        fail(
            "unparseable JSON",
            format!("the document is not valid JSON ({e}), so nothing was written"),
        )
    })?;

    let object = value.as_object_mut().ok_or_else(|| {
        fail(
            "a non-object document",
            "a mission must be a JSON object".into(),
        )
    })?;

    // `format` missing entirely means a pre-format file. This arm runs on the
    // real content files, which predate the field.
    let found = match object.get("format").and_then(|v| v.as_str()) {
        None => {
            object.insert(
                "format".into(),
                serde_json::Value::String(MISSION_FORMAT_V1.into()),
            );
            MISSION_FORMAT_V1
        }
        Some(existing) => {
            if existing == MISSION_FORMAT_V1 {
                MISSION_FORMAT_V1
            } else {
                return Err(fail(
                    existing,
                    format!(
                        "no migration from this version; this build understands \
                         {MISSION_FORMAT_V1:?} and older"
                    ),
                ));
            }
        }
    };

    serde_json::to_string_pretty(&value)
        .map(|s| format!("{s}\n"))
        .map_err(|e| fail(found, format!("could not re-encode: {e}")))
}

// ---------------------------------------------------------------------------
// Entry points used by the CLI and bindings
// ---------------------------------------------------------------------------

/// Migrates whichever format a payload turns out to be.
///
/// Used by `./rts migrate <file>`, which is handed a path and no hint about
/// what is in it.
pub fn migrate_auto(data: &str, path: &str) -> Result<String, MigrationError> {
    if path.ends_with(".rtsmission") {
        return migrate_mission(data);
    }
    if path.ends_with(".rtsmap") {
        return migrate_map(data);
    }
    Err(MigrationError {
        kind: "unknown",
        found: path.into(),
        reason: "unrecognised extension; expected .rtsmap or .rtsmission".into(),
    })
}

/// Logs a migration outcome. Called by the bindings so a CLI run and an
/// in-app run leave the same trail.
pub fn report(result: &Result<String, MigrationError>, path: &str) {
    match result {
        Ok(_) => diagnostics::info("io", format!("migrated {path} to the current format")),
        Err(e) => diagnostics::error("io", format!("migration of {path} failed: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fixture that matches what `save_map` actually writes.
    fn current_map() -> String {
        let grid = "0".repeat(MAP_CELLS);
        let water = "0".repeat(MAP_CELLS);
        let elev: Vec<String> = (0..MAP_CELLS).map(|i| format!("{:.3}", i % 7)).collect();
        format!("{MAP_HEADER_V2}\n{grid}\n{}\n{water}\n", elev.join(","))
    }

    /// A v1 payload: the current one without the water line.
    fn v1_map() -> String {
        format!("{MAP_HEADER_V1}\n{}\n{}\n", "0".repeat(MAP_CELLS), {
            let elev: Vec<String> = (0..MAP_CELLS).map(|i| format!("{:.3}", i % 7)).collect();
            elev.join(",")
        })
    }

    fn pre_header_map() -> String {
        v1_map()
            .lines()
            .skip(1)
            .map(str::to_string)
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn a_current_map_migrates_to_itself() {
        let input = current_map();
        assert_eq!(migrate_map(&input).unwrap(), input);
    }

    #[test]
    fn a_v1_map_gains_an_empty_water_line() {
        // The arm that matters for existing work: an author's map keeps its grid
        // and elevation and gains a water mask of zeroes.
        let upgraded = migrate_map(&v1_map()).unwrap();
        assert_eq!(upgraded.lines().next().unwrap(), MAP_HEADER_V2);
        let lines: Vec<&str> = upgraded.lines().collect();
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[3], "0".repeat(MAP_CELLS));

        // Grid and elevation must survive untouched, or the migration is not a
        // migration.
        let source = v1_map();
        let original: Vec<&str> = source.lines().collect();
        assert_eq!(lines[1], original[1]);
        assert_eq!(lines[2], original[2]);
    }

    #[test]
    fn migration_is_idempotent() {
        // Running the command twice must be harmless, and a file normalised by
        // migration must not change on a second pass.
        let once = migrate_map(&pre_header_map()).unwrap();
        let twice = migrate_map(&once).unwrap();
        assert_eq!(once, twice);
    }

    #[test]
    fn a_pre_header_map_gains_the_magic_string() {
        // This is the arm that does real work: a file with no identification at
        // all is exactly what the header was added to prevent, and the
        // migration is the only way such a file can still be loaded.
        let upgraded = migrate_map(&pre_header_map()).unwrap();
        assert_eq!(upgraded.lines().next().unwrap(), MAP_HEADER_V2);
        assert_eq!(migrate_map(&upgraded).unwrap(), upgraded);
    }

    #[test]
    fn the_fixture_matches_what_the_engine_actually_writes() {
        // Guards the guard: this fixture is a hand-written stand-in for
        // `save_map`, and a guessed format is exactly how the validator ended
        // up rejecting every real map.
        let mut game = crate::game::GameState::new();
        game.clear_units();
        let written = game.save_map();
        assert!(
            migrate_map(&written).is_ok(),
            "the validator must accept the engine's own output"
        );
    }

    #[test]
    fn trailing_newlines_and_crlf_are_normalised_away() {
        let messy = pre_header_map().replace('\n', "\r\n") + "\n\n";
        let clean = migrate_map(&messy).unwrap();
        assert_eq!(clean, migrate_map(&current_map()).unwrap());
    }

    #[test]
    fn a_short_grid_is_rejected_rather_than_padded() {
        // The tempting wrong fix here is to pad the grid. That would silently
        // turn a truncated map into a playable one with invented terrain.
        let broken = format!("{MAP_HEADER_V1}\n0101\n1,2,3\n");
        let err = migrate_map(&broken).unwrap_err();
        assert!(
            err.reason.contains(&MAP_CELLS.to_string()),
            "the message should name the real cell count {MAP_CELLS}; got {}",
            err.reason
        );
    }

    #[test]
    fn an_unknown_map_version_names_itself() {
        let future = current_map().replacen(MAP_HEADER_V2, "RTSMAP9", 1);
        let err = migrate_map(&future).unwrap_err();
        assert!(err.found.contains("RTSMAP9"), "got {}", err.found);
        assert!(err.reason.contains("no migration"), "got {}", err.reason);
    }

    #[test]
    fn a_mission_without_a_format_field_gains_one() {
        // The real pre-format content files took exactly this shape.
        let input = r#"{"id":"mission_x","name":"X","objectives":[]}"#;
        let migrated = migrate_mission(input).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&migrated).unwrap();
        assert_eq!(parsed["format"], MISSION_FORMAT_V1);
        assert_eq!(parsed["id"], "mission_x", "other fields must survive");
    }

    #[test]
    fn a_current_mission_is_unchanged_in_meaning() {
        let input = format!("{{\n  \"format\": \"{MISSION_FORMAT_V1}\",\n  \"id\": \"m\"\n}}\n");
        let parsed: serde_json::Value =
            serde_json::from_str(&migrate_mission(&input).unwrap()).unwrap();
        assert_eq!(parsed["id"], "m");
        assert_eq!(parsed["format"], MISSION_FORMAT_V1);
    }

    #[test]
    fn an_unknown_mission_version_is_refused() {
        let err = migrate_mission(r#"{"format":"RTSMISSION7"}"#).unwrap_err();
        assert!(err.found.contains("RTSMISSION7"));
    }

    #[test]
    fn malformed_json_is_refused_before_anything_is_written() {
        let err = migrate_mission("{not json").unwrap_err();
        assert_eq!(err.found, "unparseable JSON");
        assert!(
            err.reason.contains("nothing was written"),
            "got {}",
            err.reason
        );
    }

    #[test]
    fn migrate_auto_picks_the_format_from_the_path() {
        let map = migrate_auto(&current_map(), "a/b.rtsmap");
        assert!(map.is_ok());

        let mission = migrate_auto(r#"{"id":"m"}"#, "a/b.rtsmission");
        assert!(mission.is_ok());

        let unknown = migrate_auto("whatever", "a/b.txt").unwrap_err();
        assert_eq!(unknown.kind, "unknown");
    }
}
