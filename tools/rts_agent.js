const { spawn } = require('child_process');
const fs = require('fs');
const path = require('path');

const ARTIFACT_DIR = '/home/cjrutherford/.t3/userdata/providers/antigravity/ac0a3dfd6dddb20962cecff6ee5fe65e19d3923be20e52c5ab52ff877f7e4c32/antigravity-acp/brain/da32ead0-6cca-4c17-b222-6b130c2d9729';
const DEBUG_PORT = 9222;
const APP_URL = 'http://localhost:10800';

// Canvas is 640x480 centered at (640, 408) in 1280x800 window
function worldToScreen(worldX, worldY) {
  const screenX = Math.round(640 + (worldX * 320));
  const screenY = Math.round(408 + (worldY * 240));
  return { x: screenX, y: screenY };
}

async function getWsUrl() {
  try {
    const res = await fetch(`http://localhost:${DEBUG_PORT}/json`);
    const tabs = await res.json();
    const pageTab = tabs.find(t => t.type === 'page' && t.url.includes('10800'));
    if (pageTab) return pageTab.webSocketDebuggerUrl;
  } catch (_) {}
  return null;
}

async function ensureChrome() {
  let wsUrl = await getWsUrl();
  if (wsUrl) return wsUrl;

  console.log('Launching headless Chrome on port', DEBUG_PORT, '...');
  const chrome = spawn('google-chrome', [
    '--headless=new',
    '--no-sandbox',
    '--disable-gpu',
    '--window-size=1280,800',
    `--remote-debugging-port=${DEBUG_PORT}`,
    APP_URL
  ], { detached: true, stdio: 'ignore' });
  chrome.unref();

  for (let i = 0; i < 30; i++) {
    await new Promise(r => setTimeout(r, 200));
    wsUrl = await getWsUrl();
    if (wsUrl) return wsUrl;
  }
  throw new Error('Failed to connect to Chrome CDP');
}

class CdpClient {
  constructor(wsUrl) {
    this.wsUrl = wsUrl;
    this.id = 1;
    this.callbacks = new Map();
    this.consoleLogs = [];
  }

  async connect() {
    return new Promise((resolve, reject) => {
      this.ws = new WebSocket(this.wsUrl);
      this.ws.onopen = async () => {
        await this.send('Runtime.enable');
        await this.send('Page.enable');
        resolve();
      };
      this.ws.onerror = reject;
      this.ws.onmessage = (event) => {
        const msg = JSON.parse(event.data);
        if (msg.id && this.callbacks.has(msg.id)) {
          const cb = this.callbacks.get(msg.id);
          this.callbacks.delete(msg.id);
          cb(msg.result, msg.error);
        } else if (msg.method === 'Runtime.consoleAPICalled') {
          const text = msg.params.args.map(a => a.value || a.description).join(' ');
          this.consoleLogs.push(text);
        }
      };
    });
  }

  send(method, params = {}) {
    const id = ++this.id;
    return new Promise((resolve, reject) => {
      this.callbacks.set(id, (res, err) => {
        if (err) reject(err);
        else resolve(res);
      });
      this.ws.send(JSON.stringify({ id, method, params }));
    });
  }

  async mouseClick(x, y, button = 'left') {
    const btn = button === 'right' ? 'right' : 'left';
    const buttons = button === 'right' ? 2 : 1;
    await this.send('Input.dispatchMouseEvent', {
      type: 'mousePressed',
      x, y,
      button: btn,
      buttons,
      clickCount: 1,
    });
    await new Promise(r => setTimeout(r, 50));
    await this.send('Input.dispatchMouseEvent', {
      type: 'mouseReleased',
      x, y,
      button: btn,
      buttons: 0,
    });
  }

  async mouseDrag(x1, y1, x2, y2) {
    await this.send('Input.dispatchMouseEvent', {
      type: 'mousePressed',
      x: x1, y: y1,
      button: 'left',
      buttons: 1,
      clickCount: 1,
    });
    const steps = 10;
    for (let i = 1; i <= steps; i++) {
      await new Promise(r => setTimeout(r, 15));
      const curX = Math.round(x1 + (x2 - x1) * (i / steps));
      const curY = Math.round(y1 + (y2 - y1) * (i / steps));
      await this.send('Input.dispatchMouseEvent', {
        type: 'mouseMoved',
        x: curX, y: curY,
        buttons: 1,
      });
    }
    await new Promise(r => setTimeout(r, 40));
    await this.send('Input.dispatchMouseEvent', {
      type: 'mouseReleased',
      x: x2, y: y2,
      button: 'left',
      buttons: 0,
    });
  }

  async captureScreenshot(filename) {
    const res = await this.send('Page.captureScreenshot');
    const outPath = path.join(ARTIFACT_DIR, filename);
    fs.writeFileSync(outPath, Buffer.from(res.data, 'base64'));
    return outPath;
  }

  close() {
    if (this.ws) this.ws.close();
  }
}

async function main() {
  const args = process.argv.slice(2);
  const command = args[0] || 'status';

  const wsUrl = await ensureChrome();
  const cdp = new CdpClient(wsUrl);
  await cdp.connect();
  await new Promise(r => setTimeout(r, 300));

  try {
    switch (command) {
      case 'status': {
        const out = await cdp.captureScreenshot('agent_status.png');
        console.log('AGENT STATUS: Connected to Quick-RTS Client.');
        console.log('Screenshot saved to:', out);
        break;
      }

      case 'screenshot': {
        const name = args[1] || 'app_screen.png';
        const out = await cdp.captureScreenshot(name);
        console.log('SUCCESS: Saved screenshot to', out);
        break;
      }

      case 'mode': {
        const targetMode = args[1]; // 'game' or 'editor'
        if (targetMode === 'game') {
          console.log('Switching to Standalone Campaign Mode...');
          await cdp.mouseClick(645, 25, 'left');
        } else {
          console.log('Returning to Studio Editor Mode...');
          await cdp.mouseClick(1240, 24, 'left');
        }
        await new Promise(r => setTimeout(r, 600));
        await cdp.captureScreenshot('agent_mode_switched.png');
        console.log(`SUCCESS: Mode switched to ${targetMode || 'toggled'}.`);
        break;
      }

      case 'select': {
        const x1 = parseFloat(args[1]);
        const y1 = parseFloat(args[2]);
        if (args[3] && args[4]) {
          const x2 = parseFloat(args[3]);
          const y2 = parseFloat(args[4]);
          const p1 = worldToScreen(x1, y1);
          const p2 = worldToScreen(x2, y2);
          console.log(`Marquee selecting world bounds [(${x1}, ${y1}) -> (${x2}, ${y2})]...`);
          await cdp.mouseDrag(p1.x, p1.y, p2.x, p2.y);
        } else {
          const pt = worldToScreen(x1, y1);
          console.log(`Selecting unit at world point (${x1}, ${y1}) -> Screen (${pt.x}, ${pt.y})...`);
          await cdp.mouseClick(pt.x, pt.y, 'left');
        }
        await new Promise(r => setTimeout(r, 400));
        await cdp.captureScreenshot('agent_selected.png');
        console.log('SUCCESS: Selection performed.');
        break;
      }

      case 'order':
      case 'move': {
        const wx = parseFloat(args[1]);
        const wy = parseFloat(args[2]);
        const pt = worldToScreen(wx, wy);
        console.log(`Issuing tactical order to world (${wx}, ${wy}) -> Screen (${pt.x}, ${pt.y})...`);
        await cdp.mouseClick(pt.x, pt.y, 'right');
        await new Promise(r => setTimeout(r, 800));
        await cdp.captureScreenshot('agent_order_issued.png');
        console.log('SUCCESS: Order issued.');
        break;
      }

      case 'spawn': {
        // alliance: 0=Vanguard, 1=Swarm, 2=Obsidian, 3=Gold, 4=Aether
        const alliance = parseInt(args[1], 10);
        const wx = parseFloat(args[2]);
        const wy = parseFloat(args[3]);
        // Click tool in toolbar or directly at canvas
        // Palette tool offsets in toolbar:
        const toolPositions = {
          0: 1160, // Spawn Player
          1: 1250, // Spawn Enemy
          3: 1340, // Gold Mine
          4: 1420, // Aether Rift
        };
        const toolX = toolPositions[alliance] || 1160;
        await cdp.mouseClick(toolX, 24, 'left');
        await new Promise(r => setTimeout(r, 200));
        const pt = worldToScreen(wx, wy);
        await cdp.mouseClick(pt.x, pt.y, 'left');
        await new Promise(r => setTimeout(r, 400));
        // Switch back to select tool (X ~1070)
        await cdp.mouseClick(1070, 24, 'left');
        await cdp.captureScreenshot('agent_spawned.png');
        console.log(`SUCCESS: Spawned alliance ${alliance} unit at (${wx}, ${wy}).`);
        break;
      }

      case 'mission': {
        const idx = parseInt(args[1] || '0', 10);
        console.log(`Switching scenario to mission ${idx + 1}...`);
        // Click scenario dropdown at (430, 24)
        await cdp.mouseClick(430, 24, 'left');
        await new Promise(r => setTimeout(r, 300));
        // Item 0: Y ~60, Item 1: Y ~105, Item 2: Y ~150
        const itemY = 60 + idx * 45;
        await cdp.mouseClick(430, itemY, 'left');
        await new Promise(r => setTimeout(r, 800));
        await cdp.captureScreenshot('agent_mission_loaded.png');
        console.log(`SUCCESS: Loaded campaign mission ${idx + 1}.`);
        break;
      }

      case 'play': {
        const seconds = parseInt(args[1] || '3', 10);
        console.log(`Simulating RTS gameplay for ${seconds} seconds...`);
        // Toggle play button
        await cdp.mouseClick(1180, 24, 'left');
        await new Promise(r => setTimeout(r, seconds * 1000));
        await cdp.captureScreenshot('agent_simulated.png');
        console.log(`SUCCESS: Simulation completed.`);
        break;
      }

      default:
        console.log('Usage: node tools/rts_agent.js <command> [args...]');
        console.log('Commands: status, screenshot, mode [game|editor], select, order, spawn, mission, play');
    }
  } finally {
    cdp.close();
  }
}

main().catch(err => {
  console.error('AGENT ERROR:', err);
  process.exit(1);
});
