// Drives the real application for the interface tests: it launches the debug build with the WebView2 debugging port
// open and talks to it over the Chrome DevTools Protocol. No dependencies. See README.md.
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const HERE = path.dirname(fileURLToPath(import.meta.url));
export const ROOT = path.resolve(HERE, "../../..");
export const EXE = process.env.NOVASCORE_EXE ?? path.join(ROOT, "app/src-tauri/target/debug/novascore.exe");
/** A one-staff piano, so that a test knows what is on each staff. */
export const ONE_STAFF = path.join(HERE, "fixtures/one-staff.nova");
/** Tests that open Windows file dialogs type into them: they are opt-in. */
export const NATIVE = !!process.env.NOVA_UI_NATIVE;

export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const freePort = () =>
  new Promise((resolve) => {
    const server = net.createServer().listen(0, "127.0.0.1", () => {
      const { port } = server.address();
      server.close(() => resolve(port));
    });
  });

async function until(what, check, ms = 30000) {
  const end = Date.now() + ms;
  for (;;) {
    try {
      const value = await check();
      if (value) return value;
    } catch {}
    if (Date.now() > end) throw new Error(`se agotó la espera: ${what}`);
    await sleep(100);
  }
}

/** One launch of the application, with its own data folder (recovery copy, preferences): nothing of the user's. */
export class App {
  constructor() {
    this.dir = fs.mkdtempSync(path.join(os.tmpdir(), "novascore-ui-"));
    this.recoveryFile = path.join(this.dir, "recuperacion.nova");
    this.proc = null;
    this.ws = null;
    this.id = 0;
    this.pending = new Map();
  }

  /** Launch (again), opening `score` or the blank score the application starts with. The default one is opened from a
   *  fresh copy: saving writes to the file on screen, and that must never be the fixture of the repository. */
  async start(score = ONE_STAFF) {
    assert.ok(fs.existsSync(EXE), `no está ${EXE}: compila con «npx tauri build --debug --no-bundle»`);
    if (score === ONE_STAFF) {
      score = path.join(this.dir, "one-staff.nova");
      fs.copyFileSync(ONE_STAFF, score);
    }
    const port = await freePort();
    this.exited = false;
    this.proc = spawn(EXE, score ? [score] : [], {
      stdio: "ignore",
      env: {
        ...process.env,
        NOVASCORE_DATA_DIR: this.dir,
        WEBVIEW2_USER_DATA_FOLDER: path.join(this.dir, "webview"),
        WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port} --remote-allow-origins=*`,
      },
    });
    this.proc.on("exit", () => (this.exited = true));
    const page = await until("la ventana", async () => (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find((t) => t.type === "page" && !t.url.startsWith("about:")));
    this.ws = new WebSocket(page.webSocketDebuggerUrl);
    await new Promise((resolve, reject) => ((this.ws.onopen = resolve), (this.ws.onerror = reject)));
    this.ws.onmessage = (m) => {
      const d = JSON.parse(m.data);
      this.pending.get(d.id)?.(d);
      this.pending.delete(d.id);
    };
    await this.send("Emulation.setDeviceMetricsOverride", { width: 1600, height: 1000, deviceScaleFactor: 1, mobile: false });
    await this.ready();
  }

  /** The score is on screen and the sounds are loaded. */
  async ready() {
    await until("la partitura", () => this.ev(`!window.__old && !!document.querySelector("svg.score") && document.querySelector(".status .grow").textContent.startsWith("Sonidos cargados")`), 60000);
    await sleep(300);
  }

  async reload() {
    await this.ev(`window.__old = true; location.reload()`).catch(() => {});
    await this.ready();
  }

  send(method, params = {}) {
    return new Promise((resolve) => {
      const id = ++this.id;
      this.pending.set(id, resolve);
      this.ws.send(JSON.stringify({ id, method, params }));
    });
  }

  ev = async (expression) => {
    const r = await this.send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
    if (r.result.exceptionDetails) throw new Error(`${expression.slice(0, 120)} :: ${r.result.exceptionDetails.exception?.description}`);
    return r.result.result.value;
  };

  invoke = (command, args = {}) => this.ev(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(command)}, ${JSON.stringify(args)})`);
  score = () => this.invoke("get_score");

  /**
   * Wait until the interface has applied what an action started. The core answers in order, so once two later requests
   * have been answered the replies to the action's own requests (and one follow-up) have been handled.
   */
  settle = async (extra = 60) => {
    await sleep(extra);
    if (this.exited) return;
    await this.ev(`(async () => { for (let i = 0; i < 2; i++) { await window.__TAURI_INTERNALS__.invoke("get_score"); await new Promise((r) => setTimeout(r, 20)); } })()`);
  };

  key = async (k, mods = {}) => {
    await this.ev(`window.dispatchEvent(new KeyboardEvent("keydown", ${JSON.stringify({ key: k, bubbles: true, cancelable: true, ...mods })}))`);
    await this.settle();
  };

  click = async (selector, index = 0) => {
    const found = await this.ev(`(() => { const e = document.querySelectorAll(${JSON.stringify(selector)})[${index}]; if (!e) return false; e.click(); return true; })()`);
    if (!found) throw new Error(`no existe ${selector}`);
    await this.settle(150);
  };

  command = (id) => this.click(`[data-command="${id}"]`);
  palette = (id) => this.click(`.palettes [data-command="${id}"]`);

  /** A real mouse click at window coordinates; `modifiers` as in the protocol (Ctrl 2, Shift 8). */
  mouse = async ([x, y], modifiers = 0, count = 1) => {
    for (let c = 1; c <= count; c++) for (const type of ["mousePressed", "mouseReleased"]) await this.send("Input.dispatchMouseEvent", { type, x, y, button: "left", clickCount: c, modifiers });
    await this.settle(150);
  };

  /** Which palettes are unfolded (remembered between launches). */
  openPalettes = async (names) => {
    await this.ev(`localStorage.setItem("novascore.palettes.open", ${JSON.stringify(JSON.stringify(names))})`);
    await this.reload();
  };

  /** Ask the window to close, as its close button does. */
  closeWindow = async () => {
    execFileSync("pwsh", ["-NoProfile", "-Command", `(Get-Process -Id ${this.proc.pid}).CloseMainWindow() | Out-Null`]);
    await sleep(1800);
  };

  /** Handle a Windows file dialog of the application (see scripts/ui-test/pick.ps1). */
  nativeDialog = (title, args) =>
    execFileSync("pwsh", ["-NoProfile", "-File", path.join(ROOT, "scripts/ui-test/pick.ps1"), "-ProcId", String(this.proc.pid), "-Title", title, ...args]).toString().trim();

  async kill() {
    if (this.proc && !this.exited) this.proc.kill();
    this.ws?.close();
    await until("el cierre", () => this.exited, 10000).catch(() => {});
  }

  async dispose() {
    // the whole tree: the web view's processes would otherwise keep the folder for a while
    if (this.proc && !this.exited) {
      try {
        execFileSync("taskkill", ["/PID", String(this.proc.pid), "/T", "/F"], { stdio: "ignore" });
      } catch {}
    }
    await this.kill();
    const gone = await until("borrar la carpeta temporal", () => (fs.rmSync(this.dir, { recursive: true, force: true }), true), 20000).catch(() => false);
    if (!gone) console.warn(`no se pudo borrar ${this.dir}`);
  }
}

/**
 * One test: `body` gets the application and `check(name, condition, detail)`. Steps depend on each other, so a failed
 * check does not stop the run; the test fails at the end listing all of them.
 */
export function uiTest(name, body, options = {}) {
  test(name, { timeout: 300000, ...options }, async (t) => {
    const app = new App();
    const failed = [];
    let total = 0;
    const check = (what, ok, detail = "") => {
      total++;
      if (!ok) failed.push(`${what}  ${typeof detail === "string" ? detail : JSON.stringify(detail)}`.trim());
    };
    try {
      await body(app, check);
    } finally {
      await app.dispose();
      t.diagnostic(`${name}: ${total - failed.length}/${total} comprobaciones`);
    }
    assert.deepEqual(failed, []);
  });
}
