// Grace notes: add, choose, change their pitch, hear and remove.
import { uiTest } from "./driver.js";

uiTest("notas de adorno", async (app, check) => {
  const { ev, score, invoke, key } = app;
  const first = async () => (await score()).parts[0].measures[0].events[0];
  const graces = async () => ((await first()).grace ?? []).map((g) => `${g.pitches.map((p) => "CDEFGAB"[p.step] + (p.alter ? (p.alter > 0 ? "#" : "b") : "") + p.octave).join("+")}:${g.ticks}${g.slash ? "/" : ""}${g.slur ? "~" : ""}`).join(" ");
  const drawn = (selector) => ev(`document.querySelectorAll("svg.score ${selector}").length`);
  const heard = async () => (await invoke("get_sounds")).sounds.map((s) => `${s.start}:${s.ticks}:${s.midi}`).join(" ");
  await app.start();
  await app.openPalettes(["Notas de adorno"]);
  await key("n"); await key("5"); await key("c"); await key("d"); await key("Escape"); await key("Home");
  await app.palette("grace.acciaccatura");
  check("acciaccatura sobre la nota seleccionada, ligada y a su altura", /^C\d:240\/~$/.test(await graces()), await graces());
  check("se dibuja con su tachado y su ligadura", (await drawn(".grace")) === 1 && (await drawn(".grace-slash")) === 1 && (await drawn(".grace-slur")) === 1);
  const start = await graces();
  const octave = Number(start[1]);
  await key("ArrowUp"); await key("ArrowUp");
  check("las flechas mueven el adorno, no la nota", (await graces()).startsWith(`D${octave}`) && (await first()).pitches[0].step === 0, await graces());
  await key("e");
  check("una letra lo lleva a esa altura", (await graces()).startsWith(`E${octave}`), await graces());
  check("sin escribir notas nuevas", (await score()).parts[0].measures[0].events[1].pitches[0].step === 1);
  check("suena sobre el pulso y se resta a la nota", (await heard()).startsWith(`0:60:`) && (await heard()).includes("60:420:"), await heard());
  await app.palette("grace.grace16");
  check("un segundo adorno queda junto a la nota", (await graces()).split(" ").length === 2 && (await drawn(".grace")) === 2, await graces());
  await key("ArrowLeft", { altKey: true });
  await key("ArrowDown");
  check("Alt+← elige el anterior", (await graces()).startsWith(`E${octave}`) === false && (await graces()).split(" ")[1].startsWith(`C${octave}`), await graces());
  await key("Delete");
  check("Supr quita el adorno elegido", (await graces()).split(" ").length === 1, await graces());
  check("y la nota sigue ahí", (await first()).kind === "note");
  check("el adorno que queda no está ligado", (await drawn(".grace-slur")) === 0, await graces());
  await app.palette("grace.slur");
  check("la ligadura se puede poner", (await drawn(".grace-slur")) === 1 && (await graces()).endsWith("~"), await graces());
  await key("z", { ctrlKey: true });
  await key("z", { ctrlKey: true });
  check("deshacer devuelve el adorno borrado", (await graces()).split(" ").length === 2, await graces());
  // a real click on the grace head chooses it
  const [x, y] = await ev(`(() => { const t = document.querySelector("svg.score .grace text"); const r = t.getBoundingClientRect(); const s = t.ownerSVGElement; const p = s.createSVGPoint(); p.x = Number(t.getAttribute("x")) + 3; p.y = Number(t.getAttribute("y")); const q = p.matrixTransform(s.getScreenCTM()); return [q.x, q.y]; })()`);
  await key("Home");
  await app.mouse([x, y]);
  const before = await graces();
  await key("ArrowUp");
  check("el clic elige el adorno", (await graces()) !== before && (await first()).pitches[0].step === 0, `${before} -> ${await graces()}`);
});
