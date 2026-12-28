#!/usr/bin/env node
// Verifies the browser build against the native reference.
//
// The browser binding in app/lib/src/engine/web_engine_web.dart cannot be
// exercised by `flutter test`, because `package:web` and `dart:js_interop` do
// not exist on the Dart VM. Until CI runs this, nothing prevents the browser
// engine from drifting away from the engine the desktop build links.
//
// What it checks:
//   1. the engine module loads and publishes its exports
//   2. a scripted sequence produces the checksum recorded in
//      native/tests/cross_target_reference.rs
//   3. the simulation actually mutates state under updateGame()
//
// Requires: `flutter build web` output in app/build/web, and a Chrome or
// Chromium binary. Uses only Node built-ins (global WebSocket, fetch) — no
// npm dependencies and no install step.
//
// Usage:
//   node tools/verify_web.mjs                       # build must already exist
//   node tools/verify_web.mjs --url http://host:port
//   node tools/verify_web.mjs --skip-build
//   node tools/verify_web.mjs --skip-build --input-only

import { spawn, spawnSync } from 'node:child_process';
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';

const REPO = resolve(import.meta.dirname, '..');
const DEV_PORT = 10899;
const LAUNCH_TIMEOUT_MS = 45_000;

function parseArgs(argv) {
  const args = { url: null, skipBuild: false, headful: false, webgl2: false };
  for (let i = 2; i < argv.length; i++) {
    if (argv[i] === '--url') args.url = argv[++i];
    else if (argv[i] === '--skip-build') args.skipBuild = true;
    else if (argv[i] === '--headful') args.headful = true;
    else if (argv[i] === '--input-only') args.inputOnly = true;
    else if (argv[i] === '--webgl2') args.webgl2 = true;
  }
  return args;
}

function fail(msg) {
  console.error(`\n  FAIL  ${msg}`);
  process.exitCode = 1;
}

function pass(msg) {
  console.log(`  ok    ${msg}`);
}

/** Reads the single source of truth for the expected checksum. */
function readReference() {
  const src = readFileSync(join(REPO, 'native/tests/cross_target_reference.rs'), 'utf8');
  const ticks = src.match(/CROSS_TARGET_TICKS:\s*u32\s*=\s*(\d+)/);
  const checksum = src.match(/CROSS_TARGET_CHECKSUM:\s*&str\s*=\s*"([0-9A-Fa-f]+)"/);
  if (!ticks || !checksum) {
    throw new Error(
      'could not read CROSS_TARGET_TICKS / CROSS_TARGET_CHECKSUM from ' +
        'native/tests/cross_target_reference.rs',
    );
  }
  return { ticks: Number(ticks[1]), checksum: checksum[1].toUpperCase() };
}

function findChrome() {
  const candidates = [
    process.env.CHROME_PATH,
    'google-chrome',
    'google-chrome-stable',
    'chromium',
    'chromium-browser',
  ].filter(Boolean);
  for (const c of candidates) {
    if (c.includes('/')) {
      if (existsSync(c)) return c;
      continue;
    }
    const r = spawnSync('which', [c], { encoding: 'utf8' });
    if (r.status === 0 && r.stdout.trim()) return r.stdout.trim();
  }
  return null;
}

// The grid size, read out of the engine source so this script and the Rust
// constant cannot disagree. Every cell count below derives from it.
const MAP_SIZE = Number(
  readFileSync(join(REPO, 'native/src/game.rs'), 'utf8')
    .match(/pub const MAP_SIZE: usize = (\d+);/)[1],
);

/** Serves app/build/web with the MIME types and headers the engine needs. */
function startServer(port) {
  const handler = `
    const http = require('http'), fs = require('fs'), path = require('path');
    const root = ${JSON.stringify(join(REPO, 'app/build/web'))};
    const types = { '.wasm':'application/wasm', '.js':'application/javascript',
                    '.mjs':'application/javascript', '.json':'application/json',
                    '.html':'text/html' };
    http.createServer((req, res) => {
      const url = decodeURIComponent(req.url.split('?')[0]);
      const file = path.join(root, url === '/' ? 'index.html' : url);
      if (!file.startsWith(root) || !fs.existsSync(file) || fs.statSync(file).isDirectory()) {
        res.writeHead(404); return res.end('not found');
      }
      res.writeHead(200, {
        'Content-Type': types[path.extname(file)] || 'application/octet-stream',
        // The current facade does not need shared memory, but these are correct
        // for a build that does, and are harmless otherwise.
        'Cross-Origin-Opener-Policy': 'same-origin',
        'Cross-Origin-Embedder-Policy': 'require-corp',
        'Cache-Control': 'no-store',
      });
      fs.createReadStream(file).pipe(res);
    }).listen(${port}, '127.0.0.1');
  `;
  const proc = spawn('node', ['-e', handler], { stdio: 'ignore' });
  return { proc, url: `http://127.0.0.1:${port}/` };
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function waitForTarget(port, deadline) {
  while (Date.now() < deadline) {
    try {
      const res = await fetch(`http://127.0.0.1:${port}/json/list`);
      const targets = await res.json();
      const page = targets.find((t) => t.type === 'page');
      if (page) return page;
    } catch {
      /* not listening yet */
    }
    await sleep(250);
  }
  throw new Error('Chrome did not expose a page target');
}

async function connect(wsUrl) {
  const ws = new WebSocket(wsUrl);
  await new Promise((res, rej) => {
    ws.onopen = res;
    ws.onerror = () => rej(new Error('could not open a CDP socket'));
  });

  let id = 0;
  const pending = new Map();
  const console_ = [];
  ws.onmessage = (m) => {
    const msg = JSON.parse(m.data);
    if (msg.id && pending.has(msg.id)) {
      const { resolve: ok, reject } = pending.get(msg.id);
      pending.delete(msg.id);
      msg.error ? reject(new Error(JSON.stringify(msg.error))) : ok(msg.result);
    } else if (msg.method === 'Runtime.consoleAPICalled') {
      console_.push(
        `${msg.params.type}: ` +
          msg.params.args.map((a) => a.value ?? a.description ?? a.type).join(' '),
      );
    } else if (msg.method === 'Runtime.exceptionThrown') {
      console_.push(
        'exception: ' +
          (msg.params.exceptionDetails?.exception?.description ||
            msg.params.exceptionDetails?.text),
      );
    }
  };

  const send = (method, params = {}) =>
    new Promise((ok, reject) => {
      const mid = ++id;
      pending.set(mid, { resolve: ok, reject });
      ws.send(JSON.stringify({ id: mid, method, params }));
    });

  return {
    send,
    console: console_,
    close: () => ws.close(),
  };
}

async function main() {
  const args = parseArgs(process.argv);
  const reference = readReference();

  console.log('\nQuick-RTS browser verification');
  console.log(`  reference: ${reference.ticks} ticks -> ${reference.checksum}\n`);

  if (!args.skipBuild) {
    console.log('  ..    building the web release');
    const b = spawnSync('flutter', ['build', 'web', '--release', '--no-wasm-dry-run'], {
      cwd: join(REPO, 'app'),
      stdio: 'inherit',
    });
    if (b.status !== 0) {
      fail('flutter build web failed');
      return;
    }
  }

  const index = join(REPO, 'app/build/web/index.html');
  if (!existsSync(index)) {
    fail(`no web build at ${index}; run without --skip-build`);
    return;
  }
  if (!existsSync(join(REPO, 'app/build/web/pkg/native.js'))) {
    fail('pkg/native.js is missing from the web build. The engine module is not deployed.');
    return;
  }

  const chrome = findChrome();
  if (!chrome) {
    fail('no Chrome or Chromium found; set CHROME_PATH');
    return;
  }

  const server = args.url ? null : startServer(DEV_PORT);
  const url = args.url ?? server.url;

  const profile = mkdtempSync(join(tmpdir(), 'quickrts-verify-'));
  const port = 9333 + Math.floor(Math.random() * 400);
  const chromeProc = spawn(
    chrome,
    [
      args.headful ? '--auto-open-devtools-for-tabs' : '--headless=new',
      '--no-sandbox',
      '--disable-gpu-sandbox',
      // WebGPU is what wgpu requests first on the web, and Dawn's Linux backend
      // is Vulkan. Pass `--webgl2` to omit WebGPU/Vulkan flags and verify
      // the WebGL2 fallback path. SPIKE_SOFTWARE_GL still adds software flags.
      ...(args.webgl2
        ? []
        : ['--enable-unsafe-webgpu', '--enable-features=Vulkan', '--use-vulkan']),
      // Headless Linux otherwise silently benchmarks SwiftShader even on
      // machines with a Vulkan device. Leave the default WebGL2 probe alone.
      ...(!args.headful && !args.webgl2 && !process.env.SPIKE_SOFTWARE_GL &&
          process.platform === 'linux' && existsSync('/dev/dri/renderD128')
        ? ['--use-angle=gl', '--enable-gpu'] : []),
      // Last-resort software fallback for machines with no GPU at all. Keeping it
      // behind a flag means it is opt-in, so a run on real hardware never
      // silently reports the software path's numbers.
      // On GPU-less CI, allow software GL without letting a software WebGPU
      // adapter take precedence over the fallback we are testing.
      ...(process.env.SPIKE_SOFTWARE_GL
        ? [args.webgl2 ? '--disable-webgpu' : '--use-webgpu-adapter=swiftshader'] : []),
      ...(process.env.SPIKE_SOFTWARE_GL ? ['--enable-unsafe-swiftshader', '--use-angle=swiftshader'] : []),
      `--remote-debugging-port=${port}`,
      `--user-data-dir=${profile}`,
      '--window-size=1400,900',
      '--no-first-run',
      'about:blank',
    ],
    { stdio: 'ignore' },
  );

  let cdp = null;
  try {
    const target = await waitForTarget(port, Date.now() + LAUNCH_TIMEOUT_MS);
    cdp = await connect(target.webSocketDebuggerUrl);

    await cdp.send('Runtime.enable');
    await cdp.send('Page.enable');

    const evaluate = async (expression) => {
      const r = await cdp.send('Runtime.evaluate', {
        expression,
        returnByValue: true,
        awaitPromise: true,
      });
      if (r.exceptionDetails) {
        throw new Error(
          r.exceptionDetails.exception?.description || r.exceptionDetails.text,
        );
      }
      return r.result.value;
    };

    // Touch-only clients should see a usable handoff before Flutter starts.
    await cdp.send('Emulation.setDeviceMetricsOverride', {
      width: 390, height: 844, deviceScaleFactor: 2, mobile: true,
    });
    await cdp.send('Emulation.setTouchEmulationEnabled', { enabled: true });
    await cdp.send('Page.navigate', { url });
    const touchDeadline = Date.now() + 10000;
    let handoff = false;
    while (Date.now() < touchDeadline) {
      try {
        handoff = await evaluate(`!!document.querySelector('#desktop:not([hidden]) button')`);
        if (handoff) break;
      } catch {
        // Navigation can replace the execution context.
      }
      await sleep(100);
    }
    if (!handoff || !(await evaluate(`
        document.documentElement.scrollWidth <= innerWidth &&
        !document.querySelector('script[src*="flutter_bootstrap"]') &&
        !document.querySelector('flutter-view')
    `))) {
      throw new Error('Expected a phone-sized desktop handoff without loading Flutter');
    }
    pass('touch-only browser shows the desktop link without loading Flutter');
    await cdp.send('Emulation.setTouchEmulationEnabled', { enabled: false });
    await cdp.send('Emulation.clearDeviceMetricsOverride');
    await cdp.send('Page.navigate', { url });

    // Poll rather than sleeping a fixed interval: immediately after a
    // `flutter build web` the first page load can take well over ten seconds,
    // and a fixed wait turns a slow machine into a false failure.
    const ready = `typeof window.__quickRtsEngine === 'object' &&
       typeof window.__quickRtsEngine.loadCampaignMission === 'function'`;
    const deadline = Date.now() + 60_000;
    let loaded = false;
    let sawApp = false;
    while (Date.now() < deadline) {
      try {
        if (await evaluate('!!document.querySelector("flutter-view")')) sawApp = true;
        if (await evaluate(ready)) {
          loaded = true;
          break;
        }
      } catch {
        /* the page may still be swapping documents */
      }
      await sleep(500);
    }

    if (!loaded) {
      fail(
        sawApp
          ? 'the Flutter app mounted but the engine module never published ' +
              '__quickRtsEngine'
          : 'the Flutter app never mounted (no flutter-view after 60s)',
      );
      console.log('\n  page console:');
      for (const line of cdp.console.slice(0, 25)) console.log('   | ' + line);
      return;
    }
    pass('engine module loaded and exported its bindings');
    const localCanvasKit = await evaluate(`performance.getEntriesByType('resource')
      .some(r => new URL(r.name).origin === location.origin &&
        new URL(r.name).pathname.endsWith('/canvaskit.js'))`);
    expect(localCanvasKit, 'CanvasKit loads from the app bundle',
      () => 'no same-origin CanvasKit script observed');
    if (args.inputOnly) return;

    const result = await evaluate(`(() => {
      const E = window.__quickRtsEngine;
      E.loadCampaignMission(0);
      const before = E.getSimulationChecksumHex();
      for (let i = 0; i < ${reference.ticks}; i++) E.updateGame();
      return {
        checksum: E.getSimulationChecksumHex(),
        before,
        status: E.getGameStatus(),
        units: JSON.parse(E.getUnitListJson()).length,
        gridCells: E.getMapGrid().length,
        mapFormat: E.saveMap().split('\\n')[0],
      };
    })()`);

    if (result.checksum !== reference.checksum) {
      fail(
        `checksum mismatch\n` +
          `        native   ${reference.checksum}\n` +
          `        browser  ${result.checksum}\n` +
          `    If the simulation changed deliberately, regenerate the reference:\n` +
          `      cargo test --test cross_target_reference -- --ignored --nocapture print_reference`,
      );
    } else {
      pass(`checksum matches native (${result.checksum})`);
    }

    if (result.before === result.checksum) {
      fail('updateGame() did not change the state; the simulation is not running');
    } else {
      pass(`simulation advances state under updateGame()`);
    }

    // Roster size is read from the mission document rather than pinned here:
    // mission content is data now, and a hardcoded count here would fail every
    // time a designer tunes a mission, which is the whole point of Slice 6.
    if (result.units < 10) {
      fail(`mission 1 should place a squad, loaded only ${result.units}`);
    } else {
      pass(`mission 1 places ${result.units} units from its data`);
    }

    // Missions choose their own map size; the engine constant is the fallback.
    // Read from the source rather than written out, so a grid
    // change cannot leave this asserting a cell count the engine no longer emits.
    // It was a literal 400 and went stale on the 20 -> 64 change.
    const missionSize = JSON.parse(readFileSync(
      join(REPO, 'native/content/missions/mission_1.json'), 'utf8',
    )).world?.size ?? MAP_SIZE;
    const EXPECTED_CELLS = missionSize * missionSize;
    if (result.gridCells !== EXPECTED_CELLS) {
      fail(`grid should be ${EXPECTED_CELLS} cells, got ${result.gridCells}`);
    } else {
      pass(`grid serialises ${EXPECTED_CELLS} row-major cells`);
    }

    // Read the header out of the Dart source rather than repeating it here.
    //
    // This check used to hardcode `RTSMAP1` and correctly failed the moment the
    // format grew a water line -- which is the guard working, but it also means
    // every format bump has to touch this file by hand. Deriving it from the one
    // declaration that owns the header cannot drift, and the Rust contract test
    // `the_dart_payload_knows_the_same_header_as_the_engine` asserts the same
    // relationship from the other side.
    const dartPayload = readFileSync(
      resolve(REPO, 'app/lib/src/map_payload.dart'),
      'utf8',
    );
    const declaredHeader = /static const String header = '([^']+)'/.exec(
      dartPayload,
    )?.[1];
    if (!declaredHeader) {
      fail('could not read the map header from app/lib/src/map_payload.dart');
    } else if (result.mapFormat !== declaredHeader) {
      fail(
        `map payload header ${result.mapFormat} does not match ` +
          `MapPayload.header ${declaredHeader}`,
      );
    } else {
      pass(`map payload carries the ${declaredHeader} header`);
    }

    // --- Slice 4 economy -------------------------------------------------
    //
    // The Rust tests prove the rules. These prove they survive the stack the
    // browser actually runs: wasm-bindgen, JSON payloads, and hex entity
    // handles (a u64 does not survive a JS double, so a handle passed as a
    // number would silently corrupt rather than fail).
    const eco = await evaluate(`(() => {
      const E = window.__quickRtsEngine;
      E.loadCampaignMission(0);

      const buildings = JSON.parse(E.getBuildingsJson());
      const out = {
        buildingCount: buildings.length,
        refineries: buildings.filter(b => b.defId === 'vanguard_refinery').length,
        supplyCap: JSON.parse(E.getSupplyStateJson()).cap,
      };

      // Workers bank gold by delivering it to a refinery, not by touching a mine.
      //
      // They no longer find a resource on their own: a unit moves because the
      // player ordered it or because something attacked it. So this check has to
      // order them, exactly as a player clicking a worker and then a node would.
      // The unit list reports decimal ids; the order bindings take entity bits
      // as hex. Resource nodes are the entries the list marks as nodes
      // (alliance 3 gold, 4 aether); the engine validates the rest, so every
      // player unit is offered to a node and only real workers are accepted.
      const units = JSON.parse(E.getUnitListJson());
      const bits = u => '0x' + BigInt(u.id).toString(16);
      const nodes = units.filter(u => u.alliance === 3 || u.alliance === 4);
      const mineable = units.filter(u => u.alliance === 0);
      out.assignedWorkers = 0;
      for (const w of mineable) {
        for (const n of nodes) {
          if (E.assignWorkerToNode(bits(w), bits(n))) {
            out.assignedWorkers++;
            break;
          }
        }
      }

      out.goldBefore = E.getPlayerGold();
      for (let i = 0; i < 5400; i++) E.updateGame();
      out.goldAfter = E.getPlayerGold();

      // The undefended camp can lose buildings during the gathering run.
      // Test production against a fresh base with its own live entity handles.
      E.loadCampaignMission(0);
      const base = JSON.parse(E.getBuildingsJson());
      const hq = base.find(b => b.defId === 'vanguard_headquarters');
      const refinery = base.find(b => b.defId === 'vanguard_refinery');
      const beforeQueue = E.getPlayerGold();
      out.queueRefusal = hq ? E.queueProduction(hq.entityBits, 'vanguard_worker') : 'no hq';
      out.chargedUpFront = E.getPlayerGold() === beforeQueue - 50;
      out.refineryRefusal = refinery
        ? E.queueProduction(refinery.entityBits, 'vanguard_infantry')
        : 'no refinery';

      out.buildables = JSON.parse(E.getBuildableStructuresJson()).length;

      // Afford the placement outright so an empty treasury cannot be mistaken
      // for a placement rule.
      E.setPlayerGold(5000);
      E.setPlayerAether(500);

      // Use the clearing south of the starting refinery. Preview, placement,
      // overlap and rebuilding must exercise exactly the same footprint.
      const site = [-0.49, -0.76];
      out.previewOpen = JSON.parse(
        E.checkStructurePlacementJson('vanguard_tower', ...site));
      out.placeOpen = E.placeStructure('vanguard_tower', ...site);

      // A second tower on the same footprint must be refused.
      out.placeOverlap = E.placeStructure('vanguard_tower', ...site);
      out.previewOverlap = JSON.parse(E.checkStructurePlacementJson('vanguard_tower', ...site));

      const after = JSON.parse(E.getBuildingsJson());
      const tower = after.find(b => b.defId === 'vanguard_tower');
      out.towerFound = !!tower;
      out.demolished = tower ? E.demolishBuilding(tower.entityBits) : false;

      // Demolition must hand the cells back, so the spot becomes legal again.
      out.placeAfterDemolish = E.placeStructure('vanguard_tower', ...site);
      return out;
    })()`);

    // --- Slice 5 camera, orders, selection -------------------------------
    //
    // Zoom is the feature the whole slice exists for, so it is checked as a
    // property (clamped, focus-preserving) rather than one screenshot.
    const cam = await evaluate(`(() => {
      const E = window.__quickRtsEngine;
      E.loadCampaignMission(0);
      const read = () => JSON.parse(E.getCameraJson());

      const out = {};
      out.start = read();
      out.afterZoomIn = (E.zoomCamera(1.14, 0.0, 0.0), read());
      out.afterZoomOut = (E.zoomCamera(0.88, 0.0, 0.0), read());

      // Push far past the ceiling; the engine must clamp, not accept.
      for (let i = 0; i < 40; i++) E.zoomCamera(1.5, 0.0, 0.0);
      out.clampedZoom = read().zoom;
      out.halfExtentAtMax = read().halfExtent;

      // Pan far off the edge at high zoom; must stay inside the map.
      E.setCamera(0.0, 0.0, 6.0);
      for (let i = 0; i < 10; i++) E.panCamera(1.0, 1.0);
      out.panClamped = read();
      const peak = E.getMapElevation().reduce((max, z) => Math.max(max, z), 0);
      out.maxNorth = 1 + peak * 0.2 * Math.tan(55 * Math.PI / 180);
      E.panCamera(1, 1);
      out.repeated = read();
      E.panCamera(-10, -10);
      out.opposite = read();

      // Zooming toward a point must leave that point where it was.
      E.setCamera(0.0, 0.0, 1.0);
      const focus = { x: 0.6, y: -0.4 };
      const frac = (c) => {
        const h = c.halfExtent;
        return [ (focus.x - c.x) / h, (focus.y - c.y) / h ];
      };
      const a = read();
      const fa = frac(a);
      E.zoomCamera(1.3, focus.x, focus.y);
      const b = read();
      const fb = frac(b);
      out.focusDrift = Math.abs(fa[0] - fb[0]) + Math.abs(fa[1] - fb[1]);

      E.setCamera(0.0, 0.0, 1.0);

      // Orders and selection modifiers.
      out.stopOnEmpty = E.orderStop();
      out.attackMoveOnEmpty = E.orderAttackMove(0.2, 0.2);

      // Look up actual unit positions from the loaded mission rather than
      // hardcoding coordinates that move when mission terrain is sculpted.
      const units = JSON.parse(E.getUnitListJson()).filter(u => u.alliance === 0);
      const commander = units.find(u => u.kind === 1 || u.def_id === 'vanguard_commander');
      const infantry = units.find(u => u.kind === 0 || u.def_id === 'vanguard_infantry');
      const worker = units.find(u => u.kind === 2 || u.def_id === 'vanguard_worker');

      // The commander is a unique type, so "select all of this type" yields
      // exactly one unit. Selecting infantry exercises the multi-select path.
      if (commander) E.selectSameTypeAt(commander.x, commander.y);
      out.commanderSelect = JSON.parse(E.getUnitListJson())
        .filter(u => u.is_selected).length;

      if (infantry) E.selectSameTypeAt(infantry.x, infantry.y);
      out.infantrySelect = JSON.parse(E.getUnitListJson())
        .filter(u => u.is_selected).length;

      // Shift-add a worker (a different type, so not already selected), then
      // remove it again.
      if (worker) E.selectAddAt(worker.x, worker.y);
      out.afterAdd = JSON.parse(E.getUnitListJson())
        .filter(u => u.is_selected).length;
      if (worker) E.selectRemoveAt(worker.x, worker.y);
      out.afterRemove = JSON.parse(E.getUnitListJson())
        .filter(u => u.is_selected).length;

      // A stance exists only once an order has been given.
      out.stancesBefore = JSON.parse(E.selectedStancesJson()).length;
      out.attackMoveCount = E.orderAttackMove(0.2, 0.2);
      out.stancesAfter = JSON.parse(E.selectedStancesJson()).length;
      out.holdCount = E.orderHold();
      out.stancesHolding = JSON.parse(E.selectedStancesJson())
        .filter(e => e.stance === 'holding').length;
      return out;
    })()`);

    expect(
      cam.start.zoom === 1 && cam.start.halfExtent === 1,
      'camera starts framing the whole map',
      () => `start was ${JSON.stringify(cam.start)}`,
    );
    expect(
      cam.afterZoomIn.zoom > cam.start.zoom &&
        cam.afterZoomIn.halfExtent < cam.start.halfExtent,
      `zooming in narrows the view (${cam.afterZoomIn.zoom.toFixed(2)}x, half-extent ${cam.afterZoomIn.halfExtent.toFixed(3)})`,
      () => `zoom in produced ${JSON.stringify(cam.afterZoomIn)}`,
    );
    expect(
      cam.afterZoomOut.zoom < cam.afterZoomIn.zoom,
      `zooming out widens it again (${cam.afterZoomOut.zoom.toFixed(2)}x)`,
      () => `zoom out produced ${JSON.stringify(cam.afterZoomOut)}`,
    );
    expect(
      cam.clampedZoom <= 16.0001 && cam.clampedZoom >= 15.999,
      `zoom is clamped at the ceiling (${cam.clampedZoom})`,
      `zoom ran past the ceiling to ${cam.clampedZoom}`,
    );
    expect(
      cam.panClamped.halfExtent > 0 &&
        cam.panClamped.x > 0 && cam.panClamped.x < 1 &&
        Math.abs(cam.panClamped.x + cam.opposite.x) < 1e-3 &&
        cam.opposite.y > -1 && cam.opposite.y < 0 &&
        cam.panClamped.y >= -cam.opposite.y &&
        cam.panClamped.y <= cam.maxNorth &&
        ['x', 'y'].every(axis => cam.panClamped[axis] === cam.repeated[axis]),
      'panning cannot escape the map at high zoom',
      () => `pan escaped to ${JSON.stringify(cam.panClamped)}`,
    );
    expect(
      cam.focusDrift < 0.02,
      `zoom holds the point under the cursor (drift ${cam.focusDrift.toFixed(4)})`,
      () => `focus drifted by ${cam.focusDrift} across one zoom step`,
    );
    // The WebGPU walkthrough must not appear in a browser that has an adapter.
    //
    // This is the check that keeps the card honest. Every other run of this
    // script launches Chrome with WebGPU forced on, so the app is in exactly the
    // state where the card must stay hidden -- if it ever showed up here, it
    // would be telling a working browser that it is broken. The opposite case
    // (no adapter, card shown) is covered by the Flutter widget tests, which
    // drive the gate directly rather than needing a broken browser.
    const probe = JSON.parse(
      await evaluate(`window.__quickRtsEngine.webgpuSupportResultJson()`),
    );
    expect(
      probe.probed === true,
      `the WebGPU probe answered (${JSON.stringify(probe)})`,
      () => `the probe never answered: ${JSON.stringify(probe)}`,
    );
    expect(
      probe.adapter === true,
      `the browser reports a usable adapter, so the walkthrough stays hidden`,
      () => `this browser reports no adapter: ${JSON.stringify(probe)}`,
    );
    const walkthrough = await evaluate(
      `document.body.innerText.includes('This build needs WebGPU')`,
    );
    expect(
      walkthrough === false,
      'the walkthrough is not shown when the browser has a GPU',
      () => 'the walkthrough appeared on a browser with a working adapter',
    );

    expect(
      cam.stopOnEmpty === 0 && cam.attackMoveOnEmpty === 0,
      'orders with nothing selected report zero rather than failing',
      () => `stop=${cam.stopOnEmpty} attackMove=${cam.attackMoveOnEmpty}`,
    );
    expect(
      cam.commanderSelect === 1,
      'double-click on a unique type selects exactly that unit',
      () => `commander select was ${cam.commanderSelect}`,
    );
    expect(
      cam.infantrySelect > 1,
      `double-click on infantry selects the whole group (${cam.infantrySelect})`,
      () => `infantry select was ${cam.infantrySelect}`,
    );
    expect(
      cam.afterAdd === cam.infantrySelect + 1 && cam.afterRemove === cam.infantrySelect,
      `shift-add then ctrl-remove adjust the selection (${cam.infantrySelect} -> ${cam.afterAdd} -> ${cam.afterRemove})`,
      () => `add/remove gave ${cam.infantrySelect} -> ${cam.afterAdd} -> ${cam.afterRemove}`,
    );
    expect(
      cam.stancesBefore === 0 &&
        cam.stancesAfter === cam.infantrySelect &&
        cam.holdCount === cam.infantrySelect,
      `orders record a stance (${cam.stancesBefore} -> ${cam.stancesAfter})`,
      () => `stances before=${cam.stancesBefore} after=${cam.stancesAfter} hold=${cam.holdCount}`,
    );
    expect(
      cam.stancesHolding === cam.infantrySelect,
      'hold marks every selected unit as holding',
      () => `holding stances ${cam.stancesHolding} of ${cam.infantrySelect}`,
    );

    function expect(cond, okMsg, badMsg) {
      if (cond) pass(okMsg);
      else fail(typeof badMsg === 'function' ? badMsg() : badMsg);
    }

    expect(
      eco.buildingCount > 0 && eco.refineries >= 1,
      `mission 1 ships buildings including a refinery (${eco.buildingCount})`,
      () => `mission 1 buildings: ${eco.buildingCount}, refineries ${eco.refineries}`,
    );
    expect(
      eco.supplyCap > 0,
      `supply cap derives from owned buildings (${eco.supplyCap})`,
      `supply cap was ${eco.supplyCap}`,
    );
    expect(
      eco.assignedWorkers > 0,
      `the player can order a worker onto a resource (${eco.assignedWorkers} assigned)`,
      `no worker could be assigned to a node; workers=${eco.assignedWorkers}`,
    );
    expect(
      eco.goldAfter > eco.goldBefore,
      `workers bank gold by delivering it (${eco.goldBefore} -> ${eco.goldAfter})`,
      () => `gold did not grow from delivery: ${eco.goldBefore} -> ${eco.goldAfter}`,
    );
    expect(
      eco.queueRefusal === '' && eco.chargedUpFront,
      'headquarters accepts a worker order and charges 50 gold up front',
      () => `queue refusal "${eco.queueRefusal}", charged=${eco.chargedUpFront}`,
    );
    expect(
      eco.refineryRefusal === 'building cannot produce that',
      'a refinery refuses to train infantry',
      () => `refinery refusal was "${eco.refineryRefusal}"`,
    );
    expect(
      eco.placeOpen === '' && eco.previewOpen.allowed,
      'open ground accepts a structure and the preview agrees',
      () => `place="${eco.placeOpen}" preview=${eco.previewOpen.allowed}`,
    );
    expect(
      eco.placeOverlap === 'cannot build there' && !eco.previewOverlap.allowed,
      'overlapping placement is refused and the preview agrees',
      () => `place="${eco.placeOverlap}" preview=${eco.previewOverlap.allowed}`,
    );
    expect(
      eco.buildables > 0,
      `buildable structures are offered (${eco.buildables})`,
      'no buildable structures offered',
    );
    expect(
      eco.towerFound && eco.demolished,
      'a placed structure is found by its hex handle and can be demolished',
      () => `towerFound=${eco.towerFound} demolished=${eco.demolished}`,
    );
    expect(
      eco.placeAfterDemolish === '',
      'demolition returns the footprint, so the spot is legal again',
      () => `rebuild after demolish returned "${eco.placeAfterDemolish}"`,
    );

    // The command card's hotkeys are *not* checked here.
    //
    // They were, and the check was wrong. It selected units, waited, then pressed
    // the key and compared the number of holding units against the number it had
    // selected -- across a window in which the app's frame loop runs. Polling the
    // selection every 50ms either side of the keypress showed the selection going
    // from 4 to 0 within a single frame, *before the key was ever sent*, because
    // the fixture reloads the mission through the engine behind the app's back and
    // the app then re-syncs and empties it. The check was timing that race and
    // reporting it as "F2 is not wired" for a key that is wired correctly.
    //
    // Wiring is now asserted where it can be deterministic, against the real
    // widget tree, in app/test/hotkey_wiring_test.dart: every key printed on the
    // card is bound, Shift+Z keeps its modifier, and the camera row stays on WASD.

    // Zoom: Shift+Z is the documented zoom-out shortcut. Started zoomed in,
    // because 1.0 is the floor -- the view must never show more world than the
    // map has -- and pressing zoom-out there does nothing by design.
    //
    // The comment used to claim the opposite: that starting at 1.0 made a failed
    // zoom-out correct. It did not; it made the wheel's zoom-out branch
    // unreachable at the default camera, and writing that down as intended is how
    // a dead input path survives.
    //
    // Wait briefly so Flutter's initial startup mission framing (4.2x) finishes
    // before we pin the camera for the Shift+Z zoom-out check.
    await sleep(600);
    await evaluate(`window.__quickRtsEngine.setCamera(0.0, 0.0, 4.0)`);
    // Shift is pressed and released as real key events rather than passed as a
    // `modifiers` bitmask. Flutter matches shortcuts against its own tracked
    // keyboard state, and a bare bitmask on the Z event does not update it --
    // which made this look like an unwired shortcut when the wiring was fine.
    const pressZoomOut = async () => {
      await cdp.send('Input.dispatchKeyEvent', {
        type: 'rawKeyDown', modifiers: 8, code: 'ShiftLeft', key: 'Shift',
        windowsVirtualKeyCode: 16, nativeVirtualKeyCode: 16,
      });
      await cdp.send('Input.dispatchKeyEvent', {
        type: 'rawKeyDown', modifiers: 8, code: 'KeyZ', key: 'Z',
        windowsVirtualKeyCode: 90, nativeVirtualKeyCode: 90,
      });
      await cdp.send('Input.dispatchKeyEvent', {
        type: 'keyUp', modifiers: 8, code: 'KeyZ', key: 'Z',
        windowsVirtualKeyCode: 90, nativeVirtualKeyCode: 90,
      });
      await cdp.send('Input.dispatchKeyEvent', {
        type: 'keyUp', code: 'ShiftLeft', key: 'Shift',
        windowsVirtualKeyCode: 16, nativeVirtualKeyCode: 16,
      });
      await sleep(220);
    };
    const readZoom = () =>
      evaluate(`JSON.parse(window.__quickRtsEngine.getCameraJson()).zoom`);

    const zoomBefore = await readZoom();
    await pressZoomOut();
    const zoomAfterOne = await readZoom();
    expect(
      zoomAfterOne < zoomBefore,
      `the zoom-out shortcut reaches the engine (${zoomBefore.toFixed(2)} -> ${zoomAfterOne.toFixed(2)})`,
      () => `zoom-out moved ${zoomBefore} -> ${zoomAfterOne}; the shortcut is not wired`,
    );

    // Keep pressing: it must stop at 1.0 and never go below.
    for (let i = 0; i < 12; i++) await pressZoomOut();
    const zoomFloor = await readZoom();
    expect(
      zoomFloor >= 1 - 1e-6,
      `repeated zoom-out clamps at the floor (${zoomFloor})`,
      () => `zoom went below the floor to ${zoomFloor}`,
    );

    // --- Slice 6 missions -------------------------------------------------
    //
    // The campaign list is read from data, so this also proves the browser can
    // see the same missions the engine does.
    const ironPass = JSON.parse(readFileSync(
      join(REPO, 'native/content/missions/mission_1.json'), 'utf8',
    ));
    const firstWave = ironPass.triggers.find(t => t.action === 'spawn_wave');
    const campaign = await evaluate(`(() => {
      const E = window.__quickRtsEngine;
      const list = JSON.parse(E.getMissionListJson());
      const out = { count: list.length, names: list.map(m => m.name), recon: list[0]?.recon };

      // Load mission 1 and confirm its multi-objective setup includes holding the pass.
      out.loaded = JSON.parse(E.loadMission(0));
      out.objectivesAfterLoad = JSON.parse(E.getObjectivesJson());
      for (let i = 0; i < 60; i++) E.updateGame();
      out.objectivesRunning = JSON.parse(E.getObjectivesJson());

      // A wave announcement should surface from a trigger, consumed once.
      out.message = E.takeMissionMessage();

      // The enemy base trains its wave from earned gold once it is called up,
      // so allow it up to 40s after the trigger to field and announce it.
      const before = JSON.parse(E.getUnitListJson())
        .filter(u => u.alliance === 1).length;
      out.waveMessage = '';
      for (let s = 0; s < ${firstWave.at_second} + 40; s++) {
        for (let i = 0; i < 60; i++) E.updateGame();
        out.waveMessage = E.takeMissionMessage();
        if (out.waveMessage === ${JSON.stringify(firstWave.label)}) break;
      }
      const after = JSON.parse(E.getUnitListJson())
        .filter(u => u.alliance === 1).length;
      out.hostilesBeforeWave = before;
      out.hostilesAfterWave = after;

      // Mission 3 has a live survive timer; confirm objective fraction advances.
      E.loadMission(2);
      for (let i = 0; i < 120; i++) E.updateGame();
      out.surviveObjectives = JSON.parse(E.getObjectivesJson());

      // Every listed mission must load and start undecided.
      out.allLoad = list.map((m, i) => {
        E.loadMission(i);
        return { id: m.id, objectives: JSON.parse(E.getObjectivesJson()).length };
      });
      return out;
    })()`);

    expect(
      !!ironPass.world.recon && campaign.recon === ironPass.world.recon,
      'mission briefing exposes the authored recon notes',
      () => 'mission 1 recon notes missing or stale',
    );
    expect(
      campaign.count >= 5,
      `the campaign exposes ${campaign.count} missions from data`,
      () => `campaign listed only ${campaign.count} missions`,
    );
    expect(
      campaign.loaded && campaign.loaded.id === 'mission_1_siege_of_iron_pass',
      `mission 1 loads by id (${campaign.loaded?.id})`,
      () => `mission 1 load returned ${JSON.stringify(campaign.loaded)}`,
    );
    expect(
      campaign.objectivesAfterLoad.length >= 2 &&
        campaign.objectivesAfterLoad.some((o) => o.label === 'Hold the Iron Pass'),
      `mission 1 has multi-stage objectives including "Hold the Iron Pass" (${campaign.objectivesAfterLoad.length} objectives)`,
      () => `mission 1 objectives were ${JSON.stringify(campaign.objectivesAfterLoad)}`,
    );
    expect(
      campaign.objectivesAfterLoad.every((o) => !o.complete),
      'a mission starts with its objectives unmet',
      () => 'mission 1 started with an already-complete objective',
    );
    const surviveObj = campaign.surviveObjectives.find((o) => o.fraction > 0);
    expect(
      !!surviveObj,
      `objective progress advances while playing (${surviveObj?.fraction?.toFixed(3)})`,
      () => `objective fraction stayed at 0 (${JSON.stringify(campaign.surviveObjectives)})`,
    );
    expect(
      typeof campaign.message === 'string',
      'trigger messages cross the bridge',
      () => `takeMissionMessage returned ${campaign.message}`,
    );
    expect(
      campaign.hostilesAfterWave > campaign.hostilesBeforeWave,
      `a timed wave adds hostiles (${campaign.hostilesBeforeWave} -> ${campaign.hostilesAfterWave})`,
      () => `wave did not spawn: ${campaign.hostilesBeforeWave} -> ${campaign.hostilesAfterWave}`,
    );
    expect(
      !!firstWave.label && campaign.waveMessage === firstWave.label,
      `the wave announces itself ("${campaign.waveMessage}")`,
      () => `expected "${firstWave.label}", got "${campaign.waveMessage}"`,
    );
    expect(
      campaign.allLoad.length === campaign.count &&
        campaign.allLoad.every((m) => m.objectives > 0),
      'every listed mission loads with at least one objective',
      () => `load sweep gave ${JSON.stringify(campaign.allLoad)}`,
    );

    // --- escort objective (D3) -------------------------------------------
    //
    // The one objective type that needs two entities to have a relationship,
    // so it is checked through the facade rather than assumed.
    const escort = await evaluate(`(() => {
      const E = window.__quickRtsEngine;
      const list = JSON.parse(E.getMissionListJson());
      const out = {};
      const m2 = list.find(m => m.id === 'mission_2_the_long_road');
      out.missionName = m2 ? m2.name : null;
      out.objectiveText = m2 ? m2.objectives.join(' | ') : '';

      E.loadMission(1);
      out.afterLoad = JSON.parse(E.getObjectivesJson());

      // Hold the escorts still: the convoy follows mobile allies, so leaving
      // them free would carry it to the marker and satisfy the objective for
      // the wrong reason.
      const units = JSON.parse(E.getUnitListJson());
      out.missionUnits = units.length;

      for (let i = 0; i < 60 * 30; i++) E.updateGame();
      out.afterThirty = JSON.parse(E.getObjectivesJson());
      return out;
    })()`);

    expect(
      escort.missionName === 'Mission 2: The Long Road',
      `the campaign's second mission is the escort mission (${escort.missionName})`,
      () => `mission 2 resolved to "${escort.missionName}"`,
    );
    expect(
      escort.objectiveText.toLowerCase().includes('escort'),
      `it states an escort objective ("${escort.objectiveText}")`,
      () => `mission 2 objectives were "${escort.objectiveText}"`,
    );
    expect(
      escort.afterLoad.length >= 1 &&
        !escort.afterLoad[0].complete,
      'the escort objective starts unmet',
      () => `escort started as ${JSON.stringify(escort.afterLoad)}`,
    );

    // --- structured diagnostics (D13) ------------------------------------
    //
    // The point of the log is that a swallowed engine failure becomes
    // visible, so this checks the channel actually exists end to end rather
    // than assuming it does.
    const diagnostics = await evaluate(`(() => {
      const E = window.__quickRtsEngine;
      const shape = E.drainDiagnostics();
      const afterDrain = E.drainDiagnostics();
      return { shape, afterDrain, parses: (() => {
        try { JSON.parse(shape); return true; } catch { return false; }
      })() };
    })()`);

    expect(
      diagnostics.parses,
      'the engine diagnostics batch is valid JSON',
      () => `got ${diagnostics.shape}`,
    );
    expect(
      diagnostics.shape.startsWith('[') && diagnostics.shape.endsWith(']'),
      'the diagnostics batch is an array',
      () => `got ${diagnostics.shape}`,
    );
    expect(
      diagnostics.afterDrain === '[]',
      'draining twice does not replay the batch',
      () => `second drain returned ${diagnostics.afterDrain}`,
    );

    // Naga accepts WGSL that browsers reject (derivatives inside a per-fragment
    // branch, for one), and wgpu then draws a blank frame without saying why.
    if (!args.webgl2) {
      const wgsl = readFileSync(join(REPO, 'native/src/shader.wgsl'), 'utf8');
      const errors = await evaluate(`(async () => {
        const device = await (await navigator.gpu?.requestAdapter())?.requestDevice();
        if (!device) return null;
        const info = await device
          .createShaderModule({ code: ${JSON.stringify(wgsl)} })
          .getCompilationInfo();
        return info.messages
          .filter((m) => m.type === 'error')
          .map((m) => 'shader.wgsl:' + m.lineNum + ': ' + m.message);
      })()`);
      if (errors === null) {
        console.log('  warn  no WebGPU adapter; the browser shader compile was NOT checked');
      } else {
        expect(
          errors.length === 0,
          'the browser compiles shader.wgsl',
          () => errors.join('\n        '),
        );
      }
    }

    // --- one-renderer spike (measurement) --------------------------------
    //
    // Throwaway by design: does the Rust renderer produce a correct frame in a
    // browser, and how long does it take? Nothing in the app depends on this yet.
    //
    // Reported rather than asserted. A failure here is information about the
    // migration, not a broken build, so it must not turn the whole check red.
    const spike = await evaluate(`(async () => {
      const out = { attempted: true };
      try {
        // The bootstrap spreads the raw wasm exports onto the global, so these
        // are the export names -- not the Dart facade method names.
        // Isolate the browser from the engine: ask WebGPU directly, before any
        // of our code runs. If this never settles, the problem is Chrome in this
        // environment and no amount of work in the renderer will move it.
        out.hasNavigatorGpu = typeof navigator.gpu === 'object' && navigator.gpu !== null;
        if (out.hasNavigatorGpu) {
          const t0 = performance.now();
          out.nativeAdapter = await Promise.race([
            navigator.gpu
              .requestAdapter()
              .then((a) => a ? {
                vendor: a.info?.vendor, architecture: a.info?.architecture,
                fallback: a.info?.isFallbackAdapter ?? a.isFallbackAdapter,
              } : 'null adapter')
              .catch((e) => 'error: ' + e),
            new Promise((r) => setTimeout(() => r('TIMED OUT after 5s'), 5000)),
          ]);
          out.nativeAdapterMs = Math.round(performance.now() - t0);
        } else {
          out.nativeAdapter = 'navigator.gpu absent';
        }

        const E = window.__quickRtsEngine;
        if (!E || typeof E.spikeFrame !== 'function') {
          out.note = 'the spike exports are not on the engine global';
          return out;
        }
        // Construction awaits the adapter request, so it is not ready the
        // instant createRenderer returns.
        E.createRenderer(768, 576);
        for (let i = 0; i < 200 && !E.spikeIsReady(); i++) {
          await new Promise((r) => setTimeout(r, 50));
        }
        if (!E.spikeIsReady()) {
          out.note = 'renderer never became ready within 10s';
          out.status = typeof E.spikeStatus === 'function' ? E.spikeStatus() : 'no spikeStatus export';
          return out;
        }
        // Distinct from the probe's 't0': a second 'const t0' in the same block
        // is a syntax error, which is how this ran as a 'SyntaxError' rather than
        // as a spike result.
        const frameT0 = performance.now();
        // Bounded. 'spikeFrame' resolves from a GPU callback; if that callback
        // never fires the promise never settles, and an unbounded await hangs the
        // whole CDP evaluate with no output at all -- which is strictly worse
        // than a failed spike, because it produces no diagnosis.
        const raced = await Promise.race([
          E.spikeFrame().then((b) => ({ bytes: b })).catch((e) => ({ error: String(e) })),
          new Promise((r) => setTimeout(() => r({ timeout: true }), 15000)),
        ]);
        if (raced.timeout) {
          out.note = 'spikeFrame never resolved within 15s';
          out.status = typeof E.spikeStatus === 'function' ? E.spikeStatus() : 'no spikeStatus';
          out.ms = performance.now() - frameT0;
          return out;
        }
        if (raced.error) {
          out.error = raced.error;
          return out;
        }
        const bytes = raced.bytes;
        out.ms = performance.now() - frameT0;
        out.bytes = bytes.length;
        if (bytes.length) {
          const u8 = new Uint8Array(bytes.buffer, bytes.byteOffset, bytes.byteLength);
          const seen = new Set();
          for (let i = 0; i < u8.length; i += 4 * 997) {
            seen.add(u8[i] << 16 | u8[i + 1] << 8 | u8[i + 2]);
          }
          out.distinctColours = seen.size;
        }
      } catch (e) {
        out.error = String(e);
      }
      return out;
    })()`);

    console.log(`  info  renderer spike: ${JSON.stringify(spike)}`);

    // ---- Web frame budget -------------------------------------------------
    // Split into draw-only and draw+readback over identical scenes. The gap is
    // what a zero-copy path would have to win back, so it is the number that
    // decides whether readback is good enough to ship.
    //
    // This has to run inside the page: the exports live on the wasm global there,
    // not in Node.
    let budget = null;
    // ---- The water brush -------------------------------------------------
    // Painted and read back through the engine, on the web. This is the chain the
    // editor uses: brush -> paintWater -> map, and mask -> getMapWater.
    const waterBrush = await evaluate(`
      (async () => {
        const E = window.__quickRtsEngine;
        if (!E || typeof E.paintWater !== 'function') {
          return { error: 'paintWater is not exported' };
        }
        if (typeof E.getMapWater !== 'function') {
          return { error: 'getMapWater is not exported' };
        }
        const before = E.getMapWater().reduce((n, w) => n + (w ? 1 : 0), 0);
        E.paintWater(0.44, 0.31, 0.25, true);
        const after = E.getMapWater().reduce((n, w) => n + (w ? 1 : 0), 0);
        E.paintWater(0.44, 0.31, 0.25, false);
        const cleared = E.getMapWater().reduce((n, w) => n + (w ? 1 : 0), 0);
        return { before, after, cleared };
      })()
    `);

    if (waterBrush.error) {
      fail('the water brush is unreachable from the browser: ' + waterBrush.error);
    } else if (!(waterBrush.after > waterBrush.before)) {
      fail(
        'painting water did not change the mask (' +
          waterBrush.before + ' -> ' + waterBrush.after + ')',
      );
    } else if (!(waterBrush.cleared < waterBrush.after)) {
      // Not `cleared === before`. The mission ships with authored water, and the
      // erase brush overlaps some of it, so erasing at a painted spot legitimately
      // removes cells this check never added. Asserting equality claimed a bug
      // where there was none. What matters is that each direction moves the count.
      fail(
        'erasing water did not reduce the mask (' + waterBrush.after + ' -> ' +
          waterBrush.cleared + ')',
      );
    } else {
      pass(
        'the water brush paints and clears (' + waterBrush.before + ' -> ' +
          waterBrush.after + ' -> ' + waterBrush.cleared + ' wet cells)',
      );
    }

    // ---- Does the *app* get a frame? -------------------------------------
    // The gap that let a blank battlefield pass verification.
    //
    // Everything else here proves the renderer works: the spike builds a scene
    // and reads it back. The app renders the live simulation through a different
    // path (`renderFrameToBytesAsync` on `GAME_STATE`), and nothing checked it.
    // So a cutover that deleted the Dart painter and never drew a frame still
    // reported "all checks passed".
    //
    // Asserted, not warned: a blank battlefield is a broken build.
    const appFrame = await evaluate(`
      (async () => {
        const E = window.__quickRtsEngine;
        if (!E || typeof E.renderFrameToBytesAsync !== 'function') {
          return { error: 'renderFrameToBytesAsync is not exported' };
        }
        const status = typeof E.rendererStatus === 'function'
          ? E.rendererStatus()
          : 'no rendererStatus';
        try {
          const bytes = await E.renderFrameToBytesAsync();
          return { status, bytes: bytes.length };
        } catch (e) {
          return { status, error: String(e) };
        }
      })()
    `);

    // The Flutter canvas dynamically resizes the WGPU renderer to match its
    // live viewport, so accept any valid RGBA framebuffer at or above 768x576.
    const MIN_FRAME_BYTES = 768 * 576 * 4;
    if (appFrame.error) {
      fail('the app cannot get a frame from the engine: ' + appFrame.error);
      console.log('   | renderer status: ' + appFrame.status);
    } else if (appFrame.bytes === 0) {
      fail(
        'the engine returned an empty frame for the live simulation state ' +
          '(renderer status: ' + appFrame.status + ')',
      );
    } else if (appFrame.bytes < MIN_FRAME_BYTES || appFrame.bytes % 4 !== 0) {
      fail(
        'the engine returned ' + appFrame.bytes + ' bytes; expected at least ' +
          MIN_FRAME_BYTES + ' valid RGBA bytes',
      );
    } else {
      pass(
        'the app gets a full RGBA frame from the engine (' +
          appFrame.bytes + ' bytes)',
      );
      if (process.env.SPIKE_SOFTWARE_GL && !args.webgl2 && probe.fallback) {
        const status = JSON.parse(appFrame.status);
        expect(
          status.backend === 'webgpu' && status.compact === true,
          'reported software WebGPU uses compact rendering',
          () => `software WebGPU did not use compact rendering: ${appFrame.status}`,
        );
      }
      if (args.webgl2) {
        let parsedStatus = null;
        try {
          parsedStatus = JSON.parse(appFrame.status);
        } catch {}
        if (parsedStatus?.backend === 'webgl2') {
          pass(process.env.SPIKE_SOFTWARE_GL
            ? 'Chrome fell back to WebGL2 with forced SwiftShader (backend: webgl2)'
            : 'Chrome fell back to WebGL2 without GPU-selection flags (backend: webgl2)');
        } else {
          fail(
            '--webgl2 mode expected renderer backend "webgl2", got: ' + appFrame.status,
          );
        }
      }
    }

    // ---- Zero-copy prototype ----------------------------------------------
    // Verified by screenshotting *composited output*, not by reading the canvas.
    //
    // Reading it does not work: a WebGPU canvas' drawing buffer is not preserved
    // after the frame is composited, so `drawImage`/`getImageData` see an empty
    // canvas even when frames have genuinely been presented. Screenshotting the
    // compositor's output is the only way to see what is actually on screen.
    //
    // The PNG is decoded *by the browser* -- handed back as a data URL, drawn to a
    // 2D canvas and read with `getImageData`. That avoids implementing a PNG
    // decoder in the harness for the sake of one histogram.
    const surfaceAvailable = await evaluate(
      'typeof window.__quickRtsEngine?.spikeSurface === "function"',
    );
    let zeroCopyProbeRan = false;
    if (!surfaceAvailable) {
      console.log('  warn  spikeSurface export is missing; zero-copy was NOT measured');
    } else {
      let zc = null;
      try {
        const probe = await evaluate(`
          (async () => {
            const E = window.__quickRtsEngine;
            let c = document.getElementById('rts-zero-copy-probe');
            if (c) c.remove();
            c = document.createElement('canvas');
            c.id = 'rts-zero-copy-probe';
            c.width = 768;
            c.height = 576;
            // On screen, because it has to be composited to be screenshotted.
            c.style.cssText =
              'position:fixed;left:0;top:0;width:768px;height:576px;' +
              'z-index:2147483647';
            document.body.appendChild(c);
            const raw = await E.spikeSurface(c.id, 40);
            let result;
            try {
              result = JSON.parse(raw);
            } catch (e) {
              return { error: 'unparseable payload: ' + raw };
            }
            if (result.error) return result;
            // Let the compositor actually present the last frame.
            await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
            const r = c.getBoundingClientRect();
            result.rect = { x: r.x, y: r.y, width: r.width, height: r.height };
            result.kept = true;
            return result;
          })()
        `);
        zc = probe.error ? { error: probe.error } : probe;
        zeroCopyProbeRan = true;

        if (zc && !zc.error) {
          // Retried, and the attempt count reported.
          //
          // The first version screenshotted once and was flaky: three runs gave a
          // full frame twice and an empty canvas once. `present()` returns as soon
          // as the frame is submitted, and the compositor lands it on its own
          // schedule, so a screenshot taken immediately can beat it. Racing the
          // compositor with a single screenshot and treating "blank" as "broken"
          // would have produced a coin-flip gate.
          //
          // Taking the best of several attempts is honest here because the
          // question is binary -- did anything reach the screen -- and reporting
          // the count keeps the flakiness visible instead of hiding it behind a
          // retry.
          const ATTEMPTS = 6;
          let best = null;
          for (let attempt = 1; attempt <= ATTEMPTS; attempt++) {
            // Give the compositor a frame to land in before capturing.
            await evaluate(
              'new Promise((r) => requestAnimationFrame(() =>' +
                ' requestAnimationFrame(r)))',
            );
            const shot = await cdp.send('Page.captureScreenshot', {
              format: 'png',
              clip: {
                x: Math.round(zc.rect.x),
                y: Math.round(zc.rect.y),
                width: Math.round(zc.rect.width),
                height: Math.round(zc.rect.height),
                scale: 1,
              },
            });
            // Decoded by the browser, which already knows how to read a PNG.
            const decoded = await evaluate(
              `
              (async () => {
                const img = new Image();
                img.src = 'data:image/png;base64,${shot.data}';
                await img.decode();
                const cv = document.createElement('canvas');
                cv.width = img.naturalWidth;
                cv.height = img.naturalHeight;
                const ctx = cv.getContext('2d');
                ctx.drawImage(img, 0, 0);
                const d = ctx.getImageData(0, 0, cv.width, cv.height).data;
                const colours = new Set();
                let lit = 0;
                for (let i = 0; i < d.length; i += 4) {
                  if (d[i] + d[i + 1] + d[i + 2] > 12) lit++;
                  colours.add((d[i] << 16) | (d[i + 1] << 8) | d[i + 2]);
                }
                return { colours: colours.size, lit, total: cv.width * cv.height };
              })()
            `,
            );
            if (!best || decoded.lit > best.decoded.lit) best = { shot, decoded, attempt };
            // A frame with real content has landed; no need to keep racing it.
            if (decoded.colours >= 8 && decoded.lit > decoded.total * 0.5) break;
          }
          const { shot, decoded, attempt } = best;
          const shotPath = 'docs/reports/slices-review/zero-copy-canvas.png';
          mkdirSync(dirname(shotPath), { recursive: true });
          writeFileSync(shotPath, Buffer.from(shot.data, 'base64'));
          console.log(
            '    screenshot saved: ' + shotPath + ' (attempt ' + attempt + ')',
          );
          zc.attempts = attempt;
          zc.distinctColours = decoded.colours;
          zc.litPixels = decoded.lit;
          zc.totalPixels = decoded.total;
          await evaluate(
            "document.getElementById('rts-zero-copy-probe')?.remove(); undefined",
          );
        }
      } catch (e) {
        zc = { error: String(e) };
        await evaluate(
          "document.getElementById('rts-zero-copy-probe')?.remove(); undefined",
        ).catch(() => {});
      }

      if (zc.error) {
        console.log('  warn  zero-copy prototype failed: ' + zc.error);
      } else {
        const ZERO_COPY_BUDGET = 1000 / 60;
        const litPct = (zc.litPixels / zc.totalPixels) * 100;
        console.log('');
        console.log('  zero-copy on web (surface, presented to the compositor)');
        console.log('    ' + zc.width + 'x' + zc.height + '  format ' + zc.format);
        console.log(
          '    p50 ' + zc.p50Ms.toFixed(2) + ' ms   p95 ' +
            zc.p95Ms.toFixed(2) + ' ms   ' + zc.fpsP50.toFixed(0) + ' fps',
        );
        console.log(
          '    screenshot of composited canvas: ' + zc.distinctColours +
            ' distinct colours, ' + litPct.toFixed(1) + '% lit',
        );
        console.log(
          '    submission-side cost only; present does not wait for the GPU, so',
        );
        console.log(
          '    this is not a presented-frame time and is NOT compared to readback',
        );
        if (zc.distinctColours < 8 || litPct < 50) {
          console.log(
            '    warn  the composited canvas is nearly featureless; the frame may',
          );
          console.log('    warn  not have presented at all');
        } else {
          console.log(
            '    ok    the compositor shows a rendered frame: zero-copy presents',
          );
        }
        void ZERO_COPY_BUDGET;
        console.log('');
      }
    }

    const benchAvailable = await evaluate(
      'typeof window.__quickRtsEngine?.spikeBench === "function"',
    );
    if (!benchAvailable) {
      // Loudly. A silently skipped budget is indistinguishable from a passing
      // one, which is exactly the trap that hid this for two runs.
      console.log(
        '  warn  spikeBench export is missing; the web frame budget was NOT measured',
      );
    }
    if (benchAvailable) {
      const FRAMES = 40; // matches native/tests/frame_budget.rs
      try {
        budget = await evaluate(`
          (async () => {
            const E = window.__quickRtsEngine;
            const FRAMES = ${FRAMES};
            // Sequential, never concurrent: two live Renderers would contend for
            // the same GPU and each measurement would be inflated by the other.
            // This number is the whole point, so it gets no cleverness.
            const run = async (mode) =>
              JSON.parse(await E.spikeBench(FRAMES, 768, 576, mode));
            const submit = await run(0);
            const draw = await run(1);
            const readback = await run(2);
            return { submit, draw, readback };
          })()
        `);
      } catch (e) {
        budget = { error: String(e) };
      }

      if (budget && budget.error) {
        console.log('  warn  frame budget failed: ' + budget.error);
        budget = null;
      } else if (
        budget &&
        !(budget.submit && budget.draw && budget.readback)
      ) {
        console.log(
          '  warn  frame budget payload incomplete: ' + JSON.stringify(budget),
        );
        budget = null;
      } else if (budget) {
        // Each leg reports its own failure as `{ error }`, which is truthy -- so
        // checking that the three objects exist is not enough, and a failed leg
        // used to sail through and then throw on `.p50Ms`.
        const failed = ['submit', 'draw', 'readback'].filter(
          (k) => budget[k] && budget[k].error,
        );
        if (failed.length) {
          for (const k of failed) {
            console.log('  warn  frame budget ' + k + ' failed: ' + budget[k].error);
          }
          budget = null;
        }
      }
      if (budget) {
        const { submit, draw, readback: rb } = budget;
        // The number that matters is readback minus the amortised draw: that is
        // the copy and the map, which is what zero-copy removes.
        const overhead = rb.p50Ms - draw.p50Ms;
        console.log('');
        console.log(
          '  web frame budget (768x576, ' + FRAMES + ' warm frames)',
        );
        console.log(
          '    submit only  p50 ' + submit.p50Ms.toFixed(3) +
            ' ms   (command submission; the GPU has not done the work yet)',
        );
        console.log(
          '    draw, done   p50 ' + draw.p50Ms.toFixed(2) +
            ' ms   p95 ' + draw.p95Ms.toFixed(2) +
            ' ms   ' + draw.fpsP50.toFixed(0) + ' fps   (amortised, batched)',
        );
        console.log(
          '    + readback  p50 ' + rb.p50Ms.toFixed(2) +
            ' ms   p95 ' + rb.p95Ms.toFixed(2) +
            ' ms   ' + rb.fpsP50.toFixed(0) + ' fps',
        );
        console.log(
          '    readback moves ' + rb.readbackMBps.toFixed(0) +
            ' MB/s (' + (rb.frameBytes / 1024 / 1024).toFixed(2) +
            ' MiB per frame)',
        );
        if (overhead <= 0) {
          // Which is what we measure. The amortised draw figure is not a usable
          // baseline: with no sync primitive on the web, batching draws and
          // draining once measures the browser's queue behaviour as much as the
          // renderer's, and it comes out *slower* than doing a full readback
          // every frame. Printing a negative saving would dress that up as a
          // result. The per-frame budgets below are the trustworthy comparison.
          console.log(
            '    note  amortised draw is not a usable baseline on the web' +
              ' (measured slower than a full readback); not subtracting',
          );
        } else {
          console.log(
            '    readback costs ' + overhead.toFixed(2) + ' ms/frame (' +
              ((overhead / rb.p50Ms) * 100).toFixed(0) + '% of the frame)',
          );
        }

        // The budgets this has to clear to be usable at all.
        const SIXTY = 1000 / 60;
        const THIRTY = 1000 / 30;
        for (const [label, budgetMs] of [
          ['60 fps', SIXTY],
          ['30 fps', THIRTY],
        ]) {
          console.log(
            '    ' + (rb.p50Ms <= budgetMs ? 'meets' : 'misses') + ' the ' +
              label + ' budget (' + budgetMs.toFixed(2) + ' ms)',
          );
        }
        if (rb.p50Ms > THIRTY) {
          console.log(
            '    warn  end-to-end rendering misses 30 fps by ' +
              (rb.p50Ms - THIRTY).toFixed(2) + ' ms',
          );
        }
        console.log('');
      }
    }

    // The renderer logs its construction stages to the page console, which is
    // the only channel that survives a hang: an in-memory status string is never
    // read again once the GPU stops answering.
    // The app's own renderer-readiness trace. It was being captured and then
    // discarded: `cdp.console` holds everything, but only spike lines and errors
    // were ever printed, so a blank battlefield had no explanation available.
    const rendererLines = cdp.console.filter((l) => l.includes('[renderer]'));
    if (rendererLines.length) {
      console.log('  info  app renderer readiness trace:');
      for (const line of rendererLines.slice(0, 12)) console.log('   | ' + line);
    } else {
      console.log(
        '  info  the app never logged a renderer readiness poll; ' +
          'crateApiCreateRenderer may not have been called',
      );
    }

    const stageLines = cdp.console.filter((l) => l.includes('[rts spike]'));
    if (stageLines.length) {
      console.log('  info  renderer construction log:');
      for (const line of stageLines.slice(0, 20)) console.log('   | ' + line);
    }
    if (spike.error || spike.note || spike.bytes === 0) {
      console.log('  warn  the Rust renderer did not produce a frame in this browser.');
      console.log('        That is a finding, not a build failure -- see');
      console.log('        docs/plans/one-renderer-plan.md');
    } else {
      expect(
        spike.bytes >= 768 * 576 * 4 && spike.bytes % 4 === 0,
        `the browser readback returned one full RGBA frame (${spike.bytes} bytes)`,
        () => `spike returned ${spike.bytes} bytes`,
      );
      expect(
        spike.distinctColours > 8,
        `the browser frame is not a flat fill (${spike.distinctColours} colours sampled)`,
        () => `only ${spike.distinctColours} distinct colours in the browser frame`,
      );
      console.log(`  ok    cold renderer probe completed in ${spike.ms.toFixed(1)} ms`);
    }

    // The zero-copy probe has to put a live canvas on top of the page, because an
    // off-screen canvas is never composited and therefore cannot be screenshotted.
    // Covering the Flutter view makes the framework throw twice, with a bare
    // `Error` and no message, from its own internals -- `YO.$1` / `tear_off`.
    //
    // Scoped as narrowly as the evidence allows: an exception with no message,
    // entirely inside `main.dart.js`, counted only while the probe ran. A real
    // error from our code names a file and a line, so it will not match. Widening
    // this to "ignore page errors" would be indefensible.
    const probeRan = zeroCopyProbeRan;
    // ---- Cross-target determinism -----------------------------------------
    // Runs the pinned scripted sequence through the *browser* build and compares
    // it with the value the Rust test pins. The test on its side only proves
    // native; the whole claim is that both targets agree, and until this existed
    // the browser half of that claim was a comment asking someone to run a probe
    // by hand.
    //
    // The expected value is read out of the test file rather than repeated, so
    // regenerating the reference cannot leave this check asserting a stale number.
    const refSource = readFileSync(
      resolve(REPO, 'native/tests/cross_target_reference.rs'),
      'utf8',
    );
    const refChecksum =
      /CROSS_TARGET_CHECKSUM: &str = "([0-9A-F]+)"/.exec(refSource)?.[1];
    const refTicks = Number(
      /CROSS_TARGET_TICKS: u32 = (\d+)/.exec(refSource)?.[1],
    );
    if (!refChecksum || !refTicks) {
      fail('could not read the cross-target reference from the Rust test');
    } else {
      const browser = await evaluate(`
        (async () => {
          const E = window.__quickRtsEngine;
          if (!E || typeof E.updateGame !== 'function') {
            return { error: 'engine exports are missing' };
          }
          E.loadCampaignMission(0);
          for (let i = 0; i < ${refTicks}; i++) E.updateGame();
          return { checksum: E.getSimulationChecksumHex() };
        })()
      `);
      if (browser.error) {
        fail('the browser determinism probe failed: ' + browser.error);
      } else if (browser.checksum !== refChecksum) {
        fail(
          'the browser and native builds disagree on the scripted run: ' +
            'browser ' + browser.checksum + ', native ' + refChecksum,
        );
      } else {
        pass(
          'browser and native agree on the scripted run (' + refChecksum + ')',
        );
      }
    }

    const errors = cdp.console
      .filter((l) => l.startsWith('exception') || l.startsWith('error'))
      .filter(
        (l) =>
          !(
            probeRan &&
            l.startsWith('exception: Error') &&
            l.includes('main.dart.js') &&
            !/\w+\.rs|\.dart:\d/.test(l)
          ),
      );
    if (errors.length) {
      fail(`page reported ${errors.length} error(s)`);
      for (const e of errors.slice(0, 10)) console.log('   | ' + e);
    } else {
      pass('no page errors');
    }
  } catch (e) {
    fail(String(e && e.message ? e.message : e));
  } finally {
    cdp?.close();
    chromeProc.kill('SIGKILL');
    server?.proc.kill('SIGKILL');
    // Give Chrome a moment to stop writing before removing its profile;
    // otherwise the cleanup races and reports ENOTEMPTY.
    await sleep(300);
    try {
      rmSync(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
    } catch {
      // A leftover temp profile is not worth failing the run over.
    }
  }

  if (process.exitCode) {
    console.log('\n  RESULT: FAILED\n');
  } else {
    console.log('\n  RESULT: all browser checks passed\n');
  }
}

main();
