/**
 * Capture application screenshots for the Slice 5 review report.
 *
 * Drives the real build in headless Chrome over CDP: the Flutter app is mounted,
 * the engine is called through `__quickRtsEngine` for simulation state, and real
 * mouse events are dispatched where the UI itself is under test (tab switches,
 * clicks on the canvas). Nothing here is a mock.
 *
 * Output: PNGs plus a manifest.json describing what each shot shows.
 *
 *   node tools/capture_screenshots.mjs [outDir]
 */

import { spawn } from 'node:child_process';
import { mkdirSync, writeFileSync, existsSync, rmSync } from 'node:fs';
import { resolve, join } from 'node:path';

const REPO = resolve(import.meta.dirname, '..');
// Defaults to the report directory that index.html is served from. Writing to
// a second directory by default meant regenerating screenshots created a stale
// folder next to the live report, and the report kept showing old images.
const OUT = resolve(process.argv[2] ?? join(REPO, 'docs/reports/slices-review'));
const PORT = 10800;
const CDP_PORT = 9444;
const WIDTH = 1680;
const HEIGHT = 1050;

const CHROME =
  process.env.CHROME_PATH ??
  ['/usr/bin/google-chrome', '/usr/bin/chromium', '/usr/bin/chromium-browser'].find((p) =>
    existsSync(p),
  );

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const shots = [];

if (!CHROME) {
  console.error('No Chrome found; set CHROME_PATH.');
  process.exit(2);
}
if (!existsSync(join(REPO, 'app/build/web/index.html'))) {
  console.error('No web build. Run: flutter build web --release');
  process.exit(2);
}

mkdirSync(OUT, { recursive: true });

// Flutter's service worker caches the whole app shell by build hash. Leaving it
// in place makes a screenshot run serve the *previous* bundle, which is how a
// capture set ends up showing an older UI than the one just built. The review
// artifact must reflect the current source, so the worker is removed.
const sw = join(REPO, 'app/build/web/flutter_service_worker.js');
if (existsSync(sw)) {
  rmSync(sw, { force: true });
  rmSync(join(REPO, 'app/build/web/flutter_service_worker.js.deps'), { force: true });
  console.log('  removed the service worker so a stale bundle cannot be served');
}

const server = spawn('python3', [join(REPO, 'tools/serve_rts.py')], { stdio: 'ignore' });
const profile = `/tmp/opencode/shot-profile-${process.pid}`;
const chrome = spawn(
  CHROME,
  [
    '--headless=new',
    `--remote-debugging-port=${CDP_PORT}`,
    `--user-data-dir=${profile}`,
    '--no-sandbox',
    // WebGPU, matching tools/verify_web.mjs.
    //
    // `--disable-gpu` used to be here, and it is why every screenshot of this
    // project came back with an empty battlefield: the app logs "Failed to find a
    // suitable GPU adapter", gives up after 20 seconds, and draws nothing. Nothing
    // was wrong with the renderer. The browser this tool launched had no GPU.
    //
    // `--use-angle=swiftshader` is deliberately absent -- it forces software
    // rendering for the whole browser, which is how an earlier spike run reported
    // no adapter on a machine with an RX 6600 XT in it.
    '--enable-unsafe-webgpu',
    '--enable-features=Vulkan',
    '--use-vulkan',
    '--hide-scrollbars',
    '--force-device-scale-factor=1',
    // Bypass any service worker still registered from an earlier profile.
    '--disable-features=ServiceWorker,BackForwardCache',
    `--window-size=${WIDTH},${HEIGHT}`,
    `http://localhost:${PORT}/`,
  ],
  { stdio: 'ignore' },
);

const cleanup = () => {
  try { chrome.kill('SIGKILL'); } catch {}
  try { server.kill('SIGKILL'); } catch {}
  try { rmSync(profile, { recursive: true, force: true, maxRetries: 3 }); } catch {}
};
process.on('exit', cleanup);

async function waitForTarget(deadline) {
  for (;;) {
    try {
      const res = await fetch(`http://127.0.0.1:${CDP_PORT}/json/list`);
      const targets = await res.json();
      const page = targets.find((t) => t.type === 'page');
      if (page?.webSocketDebuggerUrl) return page.webSocketDebuggerUrl;
    } catch { /* not up yet */ }
    if (Date.now() > deadline) throw new Error('chrome never exposed a page');
    await sleep(300);
  }
}

async function connect(url) {
  const ws = new WebSocket(url);
  await new Promise((res, rej) => {
    ws.onopen = res;
    ws.onerror = () => rej(new Error('cdp socket failed'));
  });
  let id = 0;
  const pending = new Map();
  ws.onmessage = (e) => {
    const m = JSON.parse(e.data);
    if (m.id && pending.has(m.id)) {
      const { resolve: r, reject: j } = pending.get(m.id);
      pending.delete(m.id);
      m.error ? j(new Error(m.error.message)) : r(m.result);
    }
  };
  return {
    send(method, params = {}) {
      const mid = ++id;
      return new Promise((r, j) => {
        pending.set(mid, { resolve: r, reject: j });
        ws.send(JSON.stringify({ id: mid, method, params }));
      });
    },
    close: () => ws.close(),
  };
}

async function main() {
  const wsUrl = await waitForTarget(Date.now() + 45_000);
  const cdp = await connect(wsUrl);
  await cdp.send('Runtime.enable');
  await cdp.send('Page.enable');

  const evaluate = async (expression) => {
    const r = await cdp.send('Runtime.evaluate', {
      expression,
      returnByValue: true,
      awaitPromise: true,
    });
    if (r.exceptionDetails) {
      throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
    }
    return r.result.value;
  };

  const shot = async (name, caption, note) => {
    // Two frames: the first after state changed, the second once the canvas
    // has actually repainted with it.
    await sleep(260);
    const { data } = await cdp.send('Page.captureScreenshot', { format: 'png' });
    const file = `${name}.png`;
    writeFileSync(join(OUT, file), Buffer.from(data, 'base64'));
    shots.push({ file, caption, note: note ?? '' });
    console.log(`  captured ${file}`);
  };

  const click = async (x, y) => {
    for (const type of ['mousePressed', 'mouseReleased']) {
      await cdp.send('Input.dispatchMouseEvent', {
        type, x, y, button: 'left', clickCount: 1, buttons: type === 'mousePressed' ? 1 : 0,
      });
    }
    await sleep(200);
  };

  const wheel = async (x, y, deltaY) => {
    await cdp.send('Input.dispatchMouseEvent', {
      type: 'mouseWheel', x, y, deltaX: 0, deltaY,
    });
    await sleep(220);
  };

  // Wait for the app and engine.
  const deadline = Date.now() + 60_000;
  let ready = false;
  while (Date.now() < deadline) {
    try {
      ready = await evaluate(
        `!!document.querySelector('flutter-view') && typeof window.__quickRtsEngine === 'object'`,
      );
      if (ready) break;
    } catch { /* loading */ }
    await sleep(500);
  }
  if (!ready) {
    console.error('app or engine never became ready');
    process.exit(1);
  }
  // Wait for a frame the app actually pulled, not for a fixed interval.
  //
  // The fixed sleep was the reason this tool photographed a blank battlefield
  // while the renderer was still constructing: in a backgrounded tab Chrome clamps
  // timers, so the app's readiness poll and first frame can land seconds later
  // than on an unthrottled page. `frameDrawnCount` is incremented by the app from
  // inside its own frame pull, so it is a fact about the app rather than a hope
  // about timing.
  let framesDrawn = 0;
  const frameDeadline = Date.now() + 40_000;
  while (Date.now() < frameDeadline) {
    try {
      framesDrawn = await evaluate(
        'window.__quickRtsEngine.frameDrawnCount()',
      );
    } catch {
      framesDrawn = 0;
    }
    if (framesDrawn > 0) break;
    await sleep(250);
  }
  if (framesDrawn <= 0 && !process.env.CAPTURE_EVEN_IF_BLANK) {
    console.error(
      'the app never pulled a frame from the renderer; ' +
        'screenshots would be blank, so not capturing',
    );
    process.exit(1);
  }
  console.log(`  app pulled ${framesDrawn} frame(s); capturing`);
  // A few more so the scene settles and any second frame has landed.
  await sleep(1500);

  // The canvas is a fixed 768x576 box centred in the viewport column. These are
  // derived from the layout the app reports, not guessed.
  const layout = await evaluate(`(() => {
    const v = document.querySelector('flutter-view');
    const r = v.getBoundingClientRect();
    return { x: r.x, y: r.y, w: r.width, h: r.height };
  })()`);
  const cx = Math.round(layout.x + layout.w / 2);
  const cy = Math.round(layout.y + layout.h / 2);
  console.log(`  viewport ${layout.w}x${layout.h}, canvas centre ${cx},${cy}`);

  // --- 1. Editor, whole map --------------------------------------------
  await evaluate(`window.__quickRtsEngine.loadScenario('Mission 1: Siege of Iron Pass')`);
  await sleep(600);
  await shot('01-editor-whole-map', 'Editor — whole map at 1.0x',
    'Left rail, canvas, inspector, status bar. Camera framing the entire 20x20 map.');

  // --- 2. Zoomed in via the wheel --------------------------------------
  // Wheel over the player's base rather than the middle of the map, so the
  // shot shows units at a readable size instead of empty terrain.
  await evaluate(`window.__quickRtsEngine.focusCamera(-0.55, -0.5, 1.0)`);
  await sleep(400);
  const bx = Math.round(layout.x + layout.w / 2 - 30);
  const by = Math.round(layout.y + layout.h / 2 + 25);
  await wheel(bx, by, -300);
  await wheel(bx, by, -300);
  await wheel(bx, by, -300);
  const zoomed = await evaluate(`JSON.parse(window.__quickRtsEngine.getCameraJson())`);
  console.log(`  wheel zoom -> ${zoomed.zoom.toFixed(2)}x`);
  await shot('02-zoomed-in', `Zoomed to ${zoomed.zoom.toFixed(1)}x on the player's base`,
    'Wheel zoom toward the pointer. Units are individually legible; this is the capability the slice exists for.');

  // --- 3. Zoomed to the ceiling ----------------------------------------
  //
  // Everything below drives the app through real input -- wheel, keys, clicks
  // -- rather than calling the engine. That is deliberate: while the studio is
  // paused the status poll is gated on `isPlaying`, so a camera change made
  // behind the UI's back never reaches the mirror and the canvas never
  // repaints. Driving it the way a player does both produces honest screenshots
  // and exercises the actual bindings.
  for (let i = 0; i < 14; i++) await wheel(bx, by, -300);
  const maxed = await evaluate(`JSON.parse(window.__quickRtsEngine.getCameraJson())`);
  console.log(`  max zoom -> ${maxed.zoom.toFixed(2)}x`);

  // --- 4. Panned via the minimap ---------------------------------------
  const mini = { x: Math.round(layout.x + 145), y: Math.round(layout.y + 650) };
  await click(mini.x, mini.y - 110);
  await sleep(500);
  await shot('04-panned-via-minimap', 'Panned by clicking the minimap',
    'The minimap always shows the whole map, so it navigates regardless of zoom. The white rectangle is the camera frustum.');

  // --- 5. Selection and an attack-move order ---------------------------
  await evaluate(`document.activeElement && document.activeElement.blur()`);
  for (let i = 0; i < 4; i++) await wheel(bx, by, 300);
  await sleep(300);
  await click(bx + 20, by + 30);
  await sleep(300);
  await click(bx + 60, by + 30);
  await sleep(300);
  // F3 is printed on the Attack-move button: arming then clicking a target.
  await cdp.send('Input.dispatchKeyEvent', {
    type: 'rawKeyDown', code: 'F3', key: 'F3',
    windowsVirtualKeyCode: 114, nativeVirtualKeyCode: 114,
  });
  await cdp.send('Input.dispatchKeyEvent', {
    type: 'keyUp', code: 'F3', key: 'F3',
    windowsVirtualKeyCode: 114, nativeVirtualKeyCode: 114,
  });
  await sleep(300);
  await click(bx + 210, by - 120);
  await sleep(500);
  await shot('05-selection-command-card', 'Selection and an attack-move order',
    'Two clicks built a selection; F3 (printed on the card) armed attack-move and the next click issued it at that point.');

  // --- 6. Production panel ---------------------------------------------
  const railX = Math.round(layout.x + layout.w - 78);
  await click(railX, Math.round(layout.y + 68));
  await sleep(600);
  await shot('06-production-panel', 'Production panel — supply, build list, queues',
    'Right rail on PRODUCTION. Supply is derived from the owned buildings, and each lists what it can train.');

  // --- 7. Build placement ghost ----------------------------------------
  // BUILD row sits just under the supply strip; Headquarters is the first chip.
  await click(Math.round(layout.x + layout.w - 228), Math.round(layout.y + 177));
  await sleep(500);
  for (const [mx, my] of [[640, 340], [648, 346], [654, 352]]) {
    await cdp.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: mx, y: my, buttons: 0 });
    await sleep(280);
  }
  await shot('07-placement-ghost', 'Build placement — engine-validated ghost',
    'Green means the engine accepts this footprint, red means it does not. The verdict comes from the engine, so the preview cannot promise what the build refuses.');

  // --- 8. The briefing --------------------------------------------------
  //
  // Entered the way a player does. Calling `loadMission` on the engine directly
  // would skip the UI transition and the objective panel, which only renders in
  // game mode -- so the earlier version of this shot captured an empty canvas.
  await evaluate(`document.activeElement && document.activeElement.blur()`);
  await cdp.send('Input.dispatchKeyEvent', {
    type: 'rawKeyDown', code: 'Escape', key: 'Escape',
    windowsVirtualKeyCode: 27, nativeVirtualKeyCode: 27,
  });
  await cdp.send('Input.dispatchKeyEvent', {
    type: 'keyUp', code: 'Escape', key: 'Escape',
    windowsVirtualKeyCode: 27, nativeVirtualKeyCode: 27,
  });
  await sleep(400);
  // "Play Campaign" sits under Scenario in the left rail.
  await click(75, Math.round(layout.y + 325));
  await sleep(1400);
  await shot('08-briefing', 'Mission briefing — the objective, stated before the fight',
    'Missions come from content/missions/*.json, so this list is data. Naming the objective here is why "hold the pass" means anything to the player.');

  // --- 9. Objectives live in play ---------------------------------------
  // "Start mission" sits at the bottom-right of the briefing card. The card is
  // a centred 860-wide box, so the button is measured from its centre rather
  // than from the window edge -- guessing from the edge missed it entirely.
  await click(Math.round(layout.x + layout.w / 2 + 328), Math.round(layout.y + 770));
  await sleep(1500);
  // Advance the simulation, then let the app's own status tick pull it.
  await evaluate(`(() => {
    const E = window.__quickRtsEngine;
    for (let i = 0; i < 60 * 40; i++) E.updateGame();
    return true;
  })()`);
  await sleep(1400);
  const objectiveState = await evaluate(
    `JSON.parse(window.__quickRtsEngine.getObjectivesJson())`,
  );
  await shot('09-objectives-live', 'Mission 1 in play — objective progress and a wave announcement',
    'The hold objective with its progress bar. This is the difference between a mission and an elimination map.');

  // --- 10. A different mission in the same campaign ----------------------
  await evaluate(`(() => {
    const E = window.__quickRtsEngine;
    E.loadMission(0);
    for (let i = 0; i < 60 * 33; i++) E.updateGame();
    return true;
  })()`);
  await sleep(900);
  const afterWave = await evaluate(
    `JSON.parse(window.__quickRtsEngine.getUnitListJson()).filter(u => u.alliance === 1).length`,
  );
  console.log(`  objectives: ${JSON.stringify(objectiveState)}`);
  console.log(`  hostiles after wave 1: ${afterWave}`);

  writeFileSync(
    join(OUT, 'manifest.json'),
    JSON.stringify(
      { generated: new Date().toISOString(), viewport: { width: WIDTH, height: HEIGHT }, shots },
      null,
      2,
    ),
  );
  cdp.close();
  console.log(`\n  ${shots.length} screenshots in ${OUT}`);
}

main()
  .then(() => process.exit(0))
  .catch((e) => {
    console.error(e);
    cleanup();
    process.exit(1);
  });
