// Browser-level acceptance tests for the PiBench workspace.
//
// The test drives the real UI served by a running pibenchd, observes the real
// simulation through the public API, and exercises the editor interactions.
//
//   PIBENCH_URL=http://127.0.0.1:7799 node run-ui-tests.mjs
//
// CHROME=/path/to/chromium can override the browser executable.

import { chromium } from "playwright-core";
import fs from "node:fs";

const BASE = (process.env.PIBENCH_URL || "http://127.0.0.1:7799").replace(/\/$/, "");
const CANDIDATES = [
  process.env.CHROME,
  "/home/cmo/.local/bin/chromium",
  "/usr/bin/chromium",
  "/usr/bin/chromium-browser",
  "/usr/bin/google-chrome",
  "/usr/bin/google-chrome-stable",
].filter(Boolean);
const executablePath = CANDIDATES.find((p) => fs.existsSync(p));
if (!executablePath) {
  console.error("FAIL: no Chromium executable found (set CHROME=...)");
  process.exit(2);
}

let failures = 0;
const pass = (name, extra = "") => console.log(`PASS  ${name}${extra ? "  — " + extra : ""}`);
const fail = (name, detail) => {
  failures++;
  console.log(`FAIL  ${name}${detail ? "  — " + detail : ""}`);
};
const check = (name, cond, detail) => (cond ? pass(name, detail) : fail(name, detail));

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function api(path) {
  const r = await fetch(BASE + path);
  if (!r.ok) throw new Error(`${path} -> ${r.status} ${await r.text()}`);
  return r.json();
}

async function brightesLed() {
  const s = await api("/api/state");
  let max = -1;
  for (const c of Object.values(s.components || {})) {
    if (c.led) max = Math.max(max, c.led.brightness);
  }
  return max;
}

const browser = await chromium.launch({
  executablePath,
  headless: true,
  args: ["--no-sandbox", "--disable-dev-shm-usage"],
});
const page = await browser.newPage({ viewport: { width: 1600, height: 1000 } });
const errors = [];
page.on("pageerror", (e) => errors.push(e.message));
page.on("console", (m) => {
  if (m.type() === "error") errors.push(m.text());
});

try {
  // deterministic starting point: the bundled blink + button project
  await fetch(BASE + "/api/project/default", { method: "POST" });
  await page.goto(BASE + "/", { waitUntil: "networkidle" });
  await sleep(900);

  /* ---------------- boot / rendering ---------------- */
  const title = await page.title();
  check("workspace loads", title.includes("PiBench"), title);
  await page.waitForSelector(".part", { timeout: 10000 });
  const partCount = await page.locator(".part").count();
  check("component library populated", partCount >= 10, `${partCount} parts`);
  await page.locator(".search input").fill("LED");
  await sleep(250);
  const filtered = await page.locator(".part").count();
  check("library search filters by keyword", filtered >= 2, `${filtered} LED-related parts`);
  await page.locator(".search input").fill("");
  await sleep(200);
  const termCount = await page.locator(".term").count();
  check("40-pin header rendered", termCount >= 44, `${termCount} terminals`);
  const imgCount = await page.locator(".canvas-svg image").count();
  check("part artwork rendered", imgCount >= 4, `${imgCount} SVGs`);
  const boot = await api("/api/health");
  check("sandbox available", boot.sandbox === true, JSON.stringify(boot));

  /* ---------------- run and observe ---------------- */
  await page.getByRole("button", { name: /^Run$/ }).first().click();
  let running = false;
  for (let i = 0; i < 120; i++) {
    const st = await api("/api/status");
    if (st.phase === "running") {
      running = true;
      break;
    }
    if (st.phase === "failed") break;
    await sleep(100);
  }
  check("program compiles and starts", running);
  let max = 0;
  for (let i = 0; i < 30; i++) {
    max = Math.max(max, await brightesLed());
    if (max > 0.2) break;
    await sleep(60);
  }
  check("LED lights from compiled program", max > 0.2, `brightness ${max.toFixed(2)}`);
  const st1 = await api("/api/state");
  const p17 = st1.pins.find((p) => p.bcm === 17);
  check("GPIO17 driven as output", p17 && p17.mode_name === "OUTPUT", p17?.mode_name);
  const p27 = st1.pins.find((p) => p.bcm === 27);
  check("GPIO27 pull-up reads high", p27 && p27.level === "HIGH" && p27.pull === "PUD_UP",
    `${p27?.level}/${p27?.pull}`);

  /* ---------------- input direction: hold the button ---------------- */
  const sw = page.locator('g[data-comp-id="SW1"]');
  const sb = await sw.boundingBox();
  if (sb) await page.mouse.click(sb.x + sb.width / 2, sb.y + sb.height / 2);
  await sleep(500);
  const hold = page.getByRole("button", { name: /Hold to press/ });
  if (await hold.count()) {
    const hb = await hold.boundingBox();
    await page.mouse.move(hb.x + hb.width / 2, hb.y + hb.height / 2);
    await page.mouse.down();
    await sleep(250);
    const pressed = await api("/api/state");
    check("virtual button pressed reaches the engine", pressed.components?.SW1?.pressed === true);
    await page.mouse.up();
    await sleep(250);
    const released = await api("/api/state");
    check("virtual button release reaches the engine", released.components?.SW1?.pressed === false);
  } else {
    fail("button inspector control present");
  }

  /* ---------------- inspector panels ---------------- */
  await page.locator(".tab", { hasText: "GPIO" }).click();
  await sleep(400);
  const rows = await page.locator("table.grid tbody tr").count();
  check("GPIO table lists header pins", rows >= 28, `${rows} rows`);
  const evRows = await page.locator(".console-empty").count();
  void evRows;
  await page.locator(".tab", { hasText: "Analyzer" }).click();
  await sleep(500);
  const tracePaths = await page.locator(".scope path").count();
  check("logic analyzer draws traces", tracePaths >= 2, `${tracePaths} traces`);
  await page.locator(".tab", { hasText: "Problems" }).click();
  await sleep(300);
  const problemRows = await page.locator(".problem").count();
  check("no unexpected electrical problems", problemRows === 0, `${problemRows} problems`);

  /* ---------------- restart ---------------- */
  await page.getByRole("button", { name: /^Restart$/ }).click();
  let restarted = false;
  for (let i = 0; i < 60; i++) {
    const st = await api("/api/status");
    if (st.phase === "running") {
      restarted = true;
      break;
    }
    await sleep(100);
  }
  check("restart returns to a running program", restarted);
  let relit = 0;
  for (let i = 0; i < 30; i++) {
    relit = Math.max(relit, await brightesLed());
    if (relit > 0.2) break;
    await sleep(60);
  }
  check("restarted program drives the LED again", relit > 0.2, `brightness ${relit.toFixed(2)}`);

  /* ---------------- stop and GPIO reset ---------------- */
  await page.getByRole("button", { name: /^Stop$/ }).click();
  await sleep(900);
  const st2 = await api("/api/status");
  check("stop terminates the program", st2.phase === "stopped", st2.phase);
  const after = await api("/api/state");
  const p17b = after.pins.find((p) => p.bcm === 17);
  check("GPIO state is reset after stop", p17b.mode === 0, `mode ${p17b.mode_name}`);

  /* ---------------- editor: place, wire, undo, redo ---------------- */
  const before = await api("/api/project");
  const canvas = page.locator(".canvas-svg");
  await page.locator(".part", { hasText: "LED 5 mm" }).first().dragTo(canvas, {
    targetPosition: { x: 760, y: 250 },
  });
  await sleep(450);
  let proj = await api("/api/project");
  check("library drag-and-drop places a part", proj.components.length === before.components.length + 1,
    `${before.components.length} -> ${proj.components.length}`);
  const led = proj.components.find((c) => c.part === "led-5mm-red" && c.id !== "LED1");
  await page.locator(".part", { hasText: "Resistor" }).first().dragTo(canvas, {
    targetPosition: { x: 650, y: 250 },
  });
  await sleep(450);
  proj = await api("/api/project");
  const res = proj.components.find((c) => c.part === "resistor" && c.id !== "R1");
  check("second part placed", !!res && proj.components.length === before.components.length + 2);

  if (led && res) {
    const a = await page.locator(`[data-comp="${led.id}"][data-term="anode"]`).boundingBox();
    const b = await page.locator(`[data-comp="${res.id}"][data-term="b"]`).boundingBox();
    if (a && b) {
      await page.mouse.move(a.x + a.width / 2, a.y + a.height / 2);
      await page.mouse.down();
      await page.mouse.move(b.x + b.width / 2, b.y + b.height / 2, { steps: 18 });
      await page.mouse.up();
      await sleep(450);
    }
    const wired = await api("/api/project");
    const wire = wired.wires.find(
      (w) =>
        (w.a.component === led.id && w.b.component === res.id) ||
        (w.b.component === led.id && w.a.component === res.id)
    );
    check("pin-to-pin wiring creates a netlist edge", !!wire);
    await page.keyboard.press("Control+z");
    await sleep(350);
    const undone = await api("/api/project");
    const still = undone.wires.find(
      (w) =>
        (w.a.component === led.id && w.b.component === res.id) ||
        (w.b.component === led.id && w.a.component === res.id)
    );
    check("undo removes the wire", !still);
    await page.keyboard.press("Control+y");
    await sleep(350);
    const redone = await api("/api/project");
    check("redo restores the wire", redone.wires.some(
      (w) =>
        (w.a.component === led.id && w.b.component === res.id) ||
        (w.b.component === led.id && w.a.component === res.id)
    ));
  }

  // rotate and delete the newly placed resistor
  if (res) {
    const rb = await page.locator(`g[data-comp-id="${res.id}"]`).boundingBox();
    if (rb) {
      await page.mouse.click(rb.x + rb.width / 2, rb.y + rb.height / 2);
      await page.keyboard.press("r");
      await sleep(350);
      const rotated = (await api("/api/project")).components.find((c) => c.id === res.id);
      check("rotation shortcut rotates the part", rotated && rotated.rotation === 90,
        `rotation ${rotated?.rotation}`);
      await page.keyboard.press("Delete");
      await sleep(350);
      const deleted = await api("/api/project");
      check("delete removes the part and its wires",
        !deleted.components.some((c) => c.id === res.id) &&
          !deleted.wires.some((w) => w.a.component === res.id || w.b.component === res.id));
    }
  }

  /* ---------------- save ---------------- */
  await page.keyboard.press("Control+s");
  await sleep(300);
  await page.locator(".modal input").first().fill("UI acceptance");
  await page.locator(".modal-foot .btn.primary").click();
  await sleep(900);
  const projects = await api("/api/projects");
  check("project saved from the UI", projects.some((p) => p.name === "UI acceptance"));

  /* ---------------- compiler diagnostics ---------------- */
  const broken = await api("/api/project");
  broken.source.files["main.c"] =
    "#include <wiringPi.h>\nint main(void) {\n  this is not C;\n  return 0;\n}\n";
  await fetch(BASE + "/api/project", {
    method: "PUT",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(broken),
  });
  await page.reload({ waitUntil: "networkidle" });
  await sleep(800);
  await page.getByRole("button", { name: /^Build$/ }).first().click();
  await sleep(1200);
  const st3 = await api("/api/status");
  check("compiler failure is reported", st3.phase === "failed", st3.phase);
  const diags = st3.build?.diagnostics || [];
  check(
    "compiler diagnostic has file and line",
    diags.length > 0 && diags[0].file === "main.c" && diags[0].line === 3,
    JSON.stringify(diags[0] || null)
  );
  await page.locator(".tab", { hasText: "Problems" }).click();
  await sleep(300);
  const shown = await page.locator(".problem").count();
  check("problems panel shows the error", shown >= 1, `${shown} rows`);

  /* ---------------- hybrid analog + oscilloscope ---------------- */
  await fetch(BASE + "/api/projects/06-rc-charge");
  await page.reload({ waitUntil: "networkidle" });
  await sleep(900);
  await page.getByRole("button", { name: /^Run$/ }).first().click();
  let sawAnalog = false;
  let capMax = 0;
  for (let i = 0; i < 30; i++) {
    const st = await api("/api/status");
    if (st.phase === "running") {
      const state = await api("/api/state");
      if (state.analog && state.analog_available) sawAnalog = true;
      const v = state.components?.C1?.capacitor?.voltage;
      if (typeof v === "number") capMax = Math.max(capMax, v);
      if (capMax > 2.5) break;
    }
    if (st.phase === "failed") break;
    await sleep(120);
  }
  check("ngspice hybrid mode is active", sawAnalog);
  check("capacitor charges through GPIO", capMax > 2.5, `${capMax.toFixed(2)} V`);
  await page.locator(".tab", { hasText: "Scope" }).click();
  await sleep(800);
  const chips = await page.locator(".trace-chip").count();
  check("oscilloscope shows analog traces", chips >= 2, `${chips} traces`);
  await page.getByRole("button", { name: /^Stop$/ }).click();
  await sleep(600);

  await page.locator(".tab", { hasText: "Meter" }).click();
  await sleep(250);
  const meterTitle = await page.locator("text=Digital multimeter").count();
  const probeSelects = await page.locator(".meter-panel select").count();
  check("multimeter panel opens", meterTitle > 0 && probeSelects >= 3, `${meterTitle} title, ${probeSelects} selects`);

  await page.locator(".tab", { hasText: "UART" }).click();
  await sleep(250);
  const uartTitle = await page.locator("text=Virtual UART").count();
  check("UART terminal panel opens", uartTitle > 0);

  await page.locator(".tab", { hasText: "Analyzer" }).click();
  await sleep(250);
  const decoder = page.locator(".analyzer select").first();
  await decoder.selectOption("i2c");
  await sleep(300);
  const decoded = await page.locator("text=Decoded I2C").count();
  check("protocol decoder is selectable", decoded > 0);


  /* ---------------- schematic view and shared netlist ---------------- */
  await fetch(BASE + "/api/projects/06-rc-charge");
  await page.reload({ waitUntil: "networkidle" });
  await sleep(700);
  const beforeNets = await api("/api/state");
  const netPairs = (st) =>
    Object.entries(st.net_of || {})
      .map(([k, v]) => `${k}:${v}`)
      .sort()
      .join("|");
  const netSig = netPairs(beforeNets);
  await page.locator(".view-tab", { hasText: "Schematic" }).click();
  await sleep(800);
  const schParts = await page.locator(".schematic-part").count();
  check("schematic view renders symbols", schParts >= 3, `${schParts} symbols`);
  const afterNets = await api("/api/state");
  check(
    "schematic and breadboard share one netlist",
    netPairs(afterNets) === netSig,
    `${Object.keys(afterNets.net_of || {}).length} terminals`
  );
  const beforeDrag = await api("/api/project");
  const dragId = await page.locator(".schematic-part").first().getAttribute("data-comp-id");
  const beforeX = beforeDrag.schematic?.components?.[dragId]?.x;
  const beforeBreadX = beforeDrag.components.find((c) => c.id === dragId)?.x;
  const schFirst = page.locator(".schematic-part").first();
  const schBox = await schFirst.boundingBox();
  if (schBox) {
    await page.mouse.move(schBox.x + schBox.width / 2, schBox.y + schBox.height / 2);
    await page.mouse.down();
    await page.mouse.move(schBox.x + schBox.width / 2 + 70, schBox.y + schBox.height / 2 + 20);
    await page.mouse.up();
    await sleep(500);
  }
  const layoutProject = await api("/api/project");
  check(
    "schematic positions persist independently",
    Object.keys(layoutProject.schematic?.components || {}).length >= 3,
    `${Object.keys(layoutProject.schematic?.components || {}).length} placements`
  );
  const afterX = layoutProject.schematic?.components?.[dragId]?.x;
  const afterBreadX = layoutProject.components.find((c) => c.id === dragId)?.x;
  check("moving a schematic symbol does not move the breadboard part", beforeBreadX === afterBreadX, `${beforeBreadX} / ${afterBreadX}`);
  await page.keyboard.press("Control+z");
  await sleep(500);
  const undone = await api("/api/project");
  check(
    "undo works across the schematic representation",
    typeof beforeX === "number" && Math.abs((undone.schematic?.components?.[dragId]?.x ?? 0) - beforeX) < 0.6,
    `${beforeX} → ${afterX} → ${undone.schematic?.components?.[dragId]?.x}`
  );

  /* ---------------- image export ---------------- */
  await page.locator('button[title="Export circuit as PNG or SVG"]').click();
  await sleep(250);
  const dl = page.waitForEvent("download", { timeout: 15000 });
  await page.getByRole("button", { name: /Export PNG/ }).click();
  const download = await dl;
  check("PNG circuit export downloads", download.suggestedFilename().endsWith("-schematic.png"), download.suggestedFilename());
  await page.locator('button[title="Export circuit as PNG or SVG"]').click();
  await sleep(200);
  await page.locator(".seg-btn", { hasText: "SVG" }).click();
  const dl2 = page.waitForEvent("download", { timeout: 15000 });
  await page.getByRole("button", { name: /Export SVG/ }).click();
  const download2 = await dl2;
  check("SVG circuit export downloads", download2.suggestedFilename().endsWith(".svg"), download2.suggestedFilename());

  /* ---------------- switching views during a run ---------------- */
  await page.locator(".view-tab", { hasText: "Breadboard" }).click();
  await sleep(300);
  await page.getByRole("button", { name: /^Run$/ }).first().click();
  let runStarted = false;
  for (let i = 0; i < 60; i++) {
    if ((await api("/api/status")).phase === "running") { runStarted = true; break; }
    await sleep(120);
  }
  const t0 = (await api("/api/state")).sim_time_us;
  await page.locator(".view-tab", { hasText: "Schematic" }).click();
  await sleep(900);
  const during = await api("/api/status");
  const t1 = (await api("/api/state")).sim_time_us;
  check("switching views does not stop the simulation", runStarted && during.phase === "running", during.phase);
  check("simulation time advances across the view switch", t1 > t0, `${t0} → ${t1}`);
  await page.getByRole("button", { name: /^Stop$/ }).click();
  await sleep(400);

  /* ---------------- language intelligence ---------------- */
  const pill = (await page.locator(".lsp-pill").first().textContent().catch(() => "")) || "";
  check("clangd language server is connected", pill.trim() === "clangd", pill);
  const lsp = await api("/api/lsp/status");
  check("clangd is detected with a version", lsp.available === true && !!lsp.version, lsp.version || lsp.detail);
  await page.locator(".tab", { hasText: "Code" }).click();
  await sleep(500);
  await page.locator(".monaco-editor .view-lines").first().click();
  await page.keyboard.press("Control+End");
  await page.keyboard.type("\ndigitalW");
  await sleep(2200);
  const suggestionText = await page.locator(".suggest-widget .monaco-list-row").first().textContent().catch(() => "");
  check(
    "clangd completes WiringPi identifiers",
    (suggestionText || "").includes("digitalWrite"),
    suggestionText || "no completion"
  );
  await page.keyboard.press("Escape");

  /* ---------------- DS18B20 example ---------------- */
  await fetch(BASE + "/api/projects/09-ds18b20-temperature");
  await page.reload({ waitUntil: "networkidle" });
  await sleep(700);
  await page.getByRole("button", { name: /^Run$/ }).first().click();
  let sawWireTemp = false;
  for (let i = 0; i < 90; i++) {
    const st = await api("/api/state");
    const ow = st.components?.T1?.one_wire;
    if (ow && ow.crc_ok && typeof ow.temperature_c === "number" && Math.abs(ow.temperature_c - 25) < 0.2) {
      sawWireTemp = true;
      break;
    }
    if ((await api("/api/status")).phase === "failed") break;
    await sleep(150);
  }
  check("DS18B20 example reads 25 C over 1-Wire", sawWireTemp);
  await page.getByRole("button", { name: /^Stop$/ }).click();
  await sleep(300);

  /* ---------------- SSD1306 example ---------------- */
  await fetch(BASE + "/api/projects/11-ssd1306-graphics");
  await page.reload({ waitUntil: "networkidle" });
  await sleep(700);
  await page.getByRole("button", { name: /^Run$/ }).first().click();
  let sawOled = false;
  for (let i = 0; i < 90; i++) {
    const st = await api("/api/state");
    const rep = st.components?.OLED?.protocol;
    if (rep && (rep.value || 0) > 100 && rep.pixels && rep.pixels.length > 100) { sawOled = true; break; }
    if ((await api("/api/status")).phase === "failed") break;
    await sleep(200);
  }
  check("SSD1306 example sends a real framebuffer", sawOled);
  const oledRects = await page.locator(".oled-view rect").count();
  check("OLED framebuffer is rendered on the part", oledRects > 10, `${oledRects} runs`);
  await page.getByRole("button", { name: /^Stop$/ }).click();
  await sleep(300);

  /* ---------------- hierarchical block editor ---------------- */
  await fetch(BASE + "/api/projects/14-hierarchical-blocks");
  await page.reload({ waitUntil: "networkidle" });
  await sleep(700);
  await page.locator('.part-group[data-comp-id="DIV"]').click();
  await sleep(300);
  const openBlock = page.getByRole("button", { name: /Open block editor/ });
  if (await openBlock.count()) {
    await openBlock.click();
    await sleep(600);
    const editor = await page.locator(".block-editor").count();
    const pins = await page.locator(".block-pin").count();
    const crumbs = await page.locator(".crumb").allTextContents();
    check("block editor opens the definition", editor === 1 && pins >= 2, `${pins} pins`);
    check("block editor shows hierarchical breadcrumbs", crumbs.includes("Main circuit") && crumbs.length >= 2, crumbs.join(" / "));
    await page.getByRole("button", { name: /^Close$/ }).last().click();
    await sleep(200);
  } else {
    fail("block editor entry point present");
  }

  /* ---------------- TP6 seven-segment display ---------------- */
  await fetch(BASE + "/api/projects/tp6-pt1-seven-segment");
  await page.reload({ waitUntil: "networkidle" });
  await sleep(700);
  await page.getByRole("button", { name: /^Run$/ }).first().click();
  await sleep(1500);
  const segCells = await page.locator(".tm1638-view rect").count();
  check("TM1638 display renders its segment cells", segCells >= 58, `${segCells} cells`);
  const litCells = await page.locator('.tm1638-view rect[fill="#ff6f5e"]').count();
  check("TM1638 counter lights real segments", litCells > 0, `${litCells} lit segments`);
  await page.getByRole("button", { name: /^Stop$/ }).click();
  await sleep(250);

  /* ---------------- Smart Robot robotics environment ---------------- */
  await fetch(BASE + "/api/project/preset", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ preset: "smart-robot" }),
  });
  await page.reload({ waitUntil: "networkidle" });
  await sleep(900);
  check("Smart Robot preset opens the Robot view", (await page.locator(".robot-map").count()) === 1);
  const missionText = await page.locator(".robot-grid").first().textContent();
  check("mission telemetry shows the oracle maximum", /135/.test(missionText || ""), (missionText || "").slice(0, 80));
  const lineChips = await page.locator(".line-chip").count();
  check("three line-sensor footprints are shown", lineChips === 3, `${lineChips} sensors`);
  check("actuator power and fault controls are present", (await page.locator(".robot-faults input").count()) >= 6);
  await page.getByRole("button", { name: /^City editor$/ }).click();
  await sleep(500);
  check("city editor opens the visual grid", (await page.locator(".city-cell").count()) === 25);
  check("city editor exposes the official text tab", (await page.getByRole("button", { name: /Official text/ }).count()) === 1);
  await page.getByRole("button", { name: /^Cancel$/ }).click();
  await sleep(200);
  // Run the motor diagnostic and verify the simulated robot is no longer at
  // the depot after real GPIO/PWM drive.
  const beforePose = (await api("/api/state")).robot.pose.y_mm;
  await page.getByRole("button", { name: /^Run$/ }).first().click();
  let moved = false;
  for (let i = 0; i < 40; i++) {
    const st = await api("/api/state");
    if (st.robot && Math.abs(st.robot.pose.y_mm - beforePose) > 20) { moved = true; break; }
    await sleep(100);
  }
  check("robot moves from real motor GPIO/PWM commands", moved);
  await page.getByRole("button", { name: /^Stop$/ }).click();
  await sleep(300);

  /* ---------------- examples browser ---------------- */
  await page.getByRole("button", { name: /Examples/ }).click();
  await sleep(900);
  const exampleCards = await page.locator(".example-card").count();
  const exampleSections = await page.locator(".examples-section").count();
  check("examples browser lists the project library", exampleCards >= 20, `${exampleCards} cards`);
  check("examples browser is categorised", exampleSections >= 6, `${exampleSections} sections`);
  await page.getByRole("button", { name: /^Close$/ }).last().click();
  await sleep(200);

  check("no browser console errors", errors.length === 0, errors.slice(0, 3).join(" | "));
} catch (e) {
  fail("unexpected exception", e.stack || String(e));
} finally {
  await browser.close();
}

console.log(failures === 0 ? "\nUI ACCEPTANCE: PASS" : `\nUI ACCEPTANCE: ${failures} FAILURE(S)`);
process.exit(failures === 0 ? 0 : 1);
