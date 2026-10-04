# Changelog

All notable changes to Quick-RTS are recorded here.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and versions follow [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## What the version numbers mean here

`0.x` is deliberate. This is pre-release software and the number says so:

- **D8** — a human keyboard-only playthrough — has not happened.
- **D10** — launching the packaged artifact in a clean container with only
  runtime dependencies — has not happened.

Until both are done, `1.0.0` would be a claim the project cannot support, so
the manifests are held at `0.1.0` and every release artifact is stamped
`status = "alpha"` in its manifest.

## [0.1.0] - 2026-10-03

First tagged build. Pre-release.

### Added

- **Rust-owned simulation with a Flutter renderer.** Game state, economy,
  combat, pathing and objectives live in Rust; both Linux and web builds draw
  it with the Flutter 2D renderer. The engine is the source of truth and the
  UI is a mirror, not the other way round.
- **Data-driven content.** Units, buildings, the economy tables and all five
  campaign missions load from JSON. Adding a mission or a unit does not
  require a Rust change.
- **Five objective types**: `eliminate`, `hold`, `survive`, `reach`, `spend`
  and `escort`. The escort objective binds a convoy to its escorts: it follows
  the nearest mobile ally, never takes an order, and only completes when the
  convoy *and* its escorts arrive together.
- **Economy**: supply-capped population, production queues with refunds,
  worker harvesting with delivery, and a placement system that rejects illegal
  ground by asking the engine rather than guessing.
- **Camera and orders**: WASD, middle-drag and wheel zoom, selection
  modifiers, Stop / Hold / Attack-move, and a navigable minimap.
- **Campaign progression**: five missions gated by an explicit `requires` DAG,
  persisted per project, with a briefing, a live objective readout and a
  completion screen.
- **Structured engine diagnostics.** The engine keeps a bounded log of typed
  events — severity, category, simulation frame — and drains it as JSON into
  the in-app studio log. Failures the engine used to print to a terminal the
  player does not have are now visible in the app.
- **`./rts release`**: stages `build/release/<version>/` with SHA-256 digests
  and a manifest. It refuses to run on a dirty tree, on disagreeing version
  numbers, or without a CHANGELOG entry for the version being released.

### Fixed

- **Silent scene loss.** `save_scene` and `save_snapshot` ended in
  `unwrap_or_default()`, so a serialisation failure produced an empty payload
  that Dart wrote to disk and reported as a successful save. Both now fail
  loudly, and Dart refuses to write an empty document.
- **Escort convoy deadlocks.** The convoy's nearest ally was itself, which
  parked it permanently in its own footprint.
- **Fabricated campaign content.** Placeholder mission names in the Dart layer
  and both bindings were replaced with the real names from the mission files.

### Known issues

- Desktop blocks on `device.poll(Maintain::Wait)` per frame. The frame loop is
  split so idle frames do no engine work, but the blocking poll remains.
- `./rts release` has never been run against a clean container.
- The campaign has not been played start to finish by a person.
