// npm test
import assert from "node:assert/strict";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { createServer } from "vite";

/** appCommands and menus loaded as the app resolves them (stand-ins replace the state: it is only used when a command runs). */
async function load() {
  const vite = await createServer({ root: fileURLToPath(new URL("..", import.meta.url)), configFile: false, logLevel: "error", server: { middlewareMode: true, hmr: false, watch: null }, optimizeDeps: { noDiscovery: true } });
  try {
    return { ...(await vite.ssrLoadModule("/src/appCommands.ts")), ...(await vite.ssrLoadModule("/src/menus.ts")) };
  } finally {
    await vite.close();
  }
}

/** Only for the keyboard: letters, cursor movement and the second form of a command that menus already offer. */
const KEYBOARD_ONLY = /^(note\.(enter|chord)\..|note\.(inputKey|leaveInput)|edit\.(next|previous|deleteBack))$/;

test("every command is offered by a menu", async () => {
  const { createAppCommands, buildMenus, SEPARATOR } = await load();
  // anything read from it is itself
  const stub: any = new Proxy(() => {}, { get: () => stub });
  const registry = createAppCommands(stub);
  const offered = new Set<string>();
  for (const menu of buildMenus(registry)) {
    for (const entry of menu.items) for (const id of typeof entry === "string" ? [entry] : entry.items) {
      if (id === SEPARATOR) continue;
      registry.get(id); // throws on an unknown id
      offered.add(id);
    }
  }
  const missing = registry.all().map((c: { id: string }) => c.id).filter((id: string) => !offered.has(id) && !KEYBOARD_ONLY.test(id));
  assert.deepEqual(missing, []);
});
