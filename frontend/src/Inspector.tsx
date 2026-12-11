import { useMemo, useState } from "react";
import { api } from "./api";
import { useStore } from "./store";
import type { ComponentManifest, Instance, Project } from "./types";
import { fmtV, Icon } from "./ui";

function pinVoltage(
  project: Project,
  snap: import("./types").Snapshot | null,
  inst: Instance,
  terminal: string
) {
  if (!snap) return null;
  const net = snap.net_of[`${inst.id}/${terminal}`];
  if (net === undefined) return null;
  return snap.nets.find((n) => n.id === net) ?? null;
}

function ComponentInspector({
  inst,
  man,
  project,
}: {
  inst: Instance;
  man: ComponentManifest;
  project: Project;
}) {
  const snap = useStore((s) => s.snapshot);
  const setInstance = useStore((s) => s.setInstance);
  const rotate = useStore((s) => s.rotateSelection);
  const rotateSch = useStore((s) => s.rotateSchematic);
  const setSchPlacement = useStore((s) => s.setSchematicPlacement);
  const view = useStore((s) => s.view);
  const schPlacement = useStore((s) => s.project?.schematic?.components?.[inst.id]);
  const del = useStore((s) => s.deleteSelection);
  const interact = (action: string, value?: number) => {
    void api.interact(inst.id, action, value).catch(() => undefined);
  };
  const press = useStore((s) => s.press);
  const setPot = useStore((s) => s.setPot);
  const toggleSwitch = useStore((s) => s.toggleSwitch);
  const model = man.sim?.model;
  const state = snap?.components?.[inst.id];
  const pins = man.terminals.filter((t) => t.kind === "pin");

  const setProp = (key: string, value: number | string | boolean) =>
    setInstance(inst.id, { props: { ...inst.props, [key]: value } });

  return (
    <>
      <div className="insp-section">
        <div className="insp-head">
          <div>
            <div className="insp-title">{man.name}</div>
            <div className="insp-sub">
              {inst.label} · {inst.id} · {man.category}
            </div>
          </div>
          <span className={`sim-badge${man.sim ? "" : " unsupported"}`}>
            <span className={`dot ${man.sim ? "live" : ""}`} />
            {man.sim ? man.sim.model : "visual only"}
          </span>
        </div>
        {!man.sim && (
          <div className="unsupported">
            This part has no simulation model. It can be placed and wired, but it does not affect the
            circuit electrically. PiBench reports this explicitly instead of pretending it works.
          </div>
        )}

        <div className="row" style={{ marginTop: 10 }}>
          <button
            className="btn sm"
            onClick={() => (view === "schematic" ? rotateSch([inst.id]) : rotate())}
            title="Rotate 90°"
          >
            <Icon name="rotate" size={12} /> Rotate
          </button>
          <button
            className="btn sm"
            onClick={() => (view === "schematic" ? setSchPlacement(inst.id, { rotation: 0 }) : setInstance(inst.id, { rotation: 0 }))}
          >
            0°
          </button>
          <button className="btn sm danger" onClick={del} title="Delete component and its wires">
            <Icon name="trash" size={12} /> Delete
          </button>
        </div>

        <div className="field">
          <label>Label</label>
          <input
            className="input"
            value={inst.label}
            onChange={(e) => setInstance(inst.id, { label: e.target.value })}
          />
        </div>

        <div className="prop-row">
          <span className="k">position</span>
          <div className="row">
            <input
              className="input"
              style={{ width: 64 }}
              type="number"
              value={Math.round(view === "schematic" ? schPlacement?.x ?? inst.x : inst.x)}
              onChange={(e) =>
                view === "schematic"
                  ? setSchPlacement(inst.id, { x: Number(e.target.value) })
                  : setInstance(inst.id, { x: Number(e.target.value) })
              }
            />
            <input
              className="input"
              style={{ width: 64 }}
              type="number"
              value={Math.round(view === "schematic" ? schPlacement?.y ?? inst.y : inst.y)}
              onChange={(e) =>
                view === "schematic"
                  ? setSchPlacement(inst.id, { y: Number(e.target.value) })
                  : setInstance(inst.id, { y: Number(e.target.value) })
              }
            />
          </div>
        </div>
        <div className="prop-row">
          <span className="k">rotation</span>
          <div className="row">
            {[0, 90, 180, 270].map((r) => (
              <button
                key={r}
                className={`btn sm${inst.rotation === r ? " primary" : ""}`}
                onClick={() => setInstance(inst.id, { rotation: r })}
              >
                {r}°
              </button>
            ))}
          </div>
        </div>

        {model === "resistor" && (
          <>
            <div className="field">
              <label>Resistance (Ω)</label>
              <input
                className="input"
                type="number"
                min={0.1}
                step={10}
                value={Number(inst.props.ohms ?? 220)}
                onChange={(e) => setProp("ohms", Math.max(0.1, Number(e.target.value)))}
              />
            </div>
            <div className="row wrap" style={{ marginTop: 6 }}>
              {[220, 330, 1000, 10000].map((v) => (
                <button key={v} className="btn sm" onClick={() => setProp("ohms", v)}>
                  {v >= 1000 ? `${v / 1000}k` : v}
                </button>
              ))}
            </div>
          </>
        )}

        {model === "button" && (
          <>
            <div className="field">
              <label>Momentary contact</label>
              <button
                className="btn"
                onPointerDown={() => press(inst.id, true)}
                onPointerUp={() => press(inst.id, false)}
                onPointerLeave={() => press(inst.id, false)}
              >
                {state?.pressed ? "Pressed — release to open" : "Hold to press"}
              </button>
            </div>
          </>
        )}

        {model === "switch" && (
          <div className="field">
            <label>Position</label>
            <div className="row">
              <button
                className={`btn sm${(state?.position ?? 0) === 0 ? " primary" : ""}`}
                onClick={() => toggleSwitch(inst.id, 0)}
              >
                L1
              </button>
              <button
                className={`btn sm${(state?.position ?? 0) === 1 ? " primary" : ""}`}
                onClick={() => toggleSwitch(inst.id, 1)}
              >
                L2
              </button>
            </div>
          </div>
        )}

        {man.category === "Blocks" && (
          <div className="field">
            <label>Reusable block</label>
            <div className="dim" style={{ marginBottom: 6 }}>
              {man.description}
            </div>
            <div className="row wrap">
              <button
                className="btn primary"
                onClick={() => useStore.getState().openBlockEditor(inst.part.slice(6))}
                title="Open the block definition in the dedicated editor"
              >
                Open block editor
              </button>
              <button
                className="btn"
                onClick={() => useStore.getState().detachBlock(inst.id)}
                title="Copy the internals into the parent circuit for one-off editing"
              >
                Detach copy
              </button>
            </div>
          </div>
        )}

        {model === "logic_input" && (
          <div className="field">
            <label>Runtime level</label>
            <button
              className={`btn${state?.digital?.outputs?.[0] ? " primary" : ""}`}
              onClick={() => interact("logic", state?.digital?.outputs?.[0] ? 0 : 1)}
            >
              {state?.digital?.outputs?.[0] ? "HIGH — click for LOW" : "LOW — click for HIGH"}
            </button>
          </div>
        )}

        {model === "photoresistor" && (
          <div className="field">
            <label>
              Illumination —{" "}
              <span className="mono">
                {Math.round((state?.sensor?.value ?? 0.5) * 100)}% ·{" "}
                {state?.sensor ? `${Math.round(state.sensor.resistance_ohm)} Ω` : "—"}
              </span>
            </label>
            <input
              type="range"
              min={0}
              max={100}
              value={Math.round((state?.sensor?.value ?? 0.5) * 100)}
              onChange={(e) => interact("illumination", Number(e.target.value) / 100)}
              style={{ width: "100%", accentColor: "var(--accent)" }}
            />
          </div>
        )}

        {model === "thermistor" && (
          <div className="field">
            <label>
              Temperature —{" "}
              <span className="mono">
                {Math.round(state?.sensor?.value ?? 25)} °C ·{" "}
                {state?.sensor ? `${Math.round(state.sensor.resistance_ohm)} Ω` : "—"}
              </span>
            </label>
            <input
              type="range"
              min={-20}
              max={120}
              step={1}
              value={Math.round(state?.sensor?.value ?? 25)}
              onChange={(e) => interact("temperature", Number(e.target.value))}
              style={{ width: "100%", accentColor: "var(--accent)" }}
            />
          </div>
        )}

        {model === "ds18b20" && (
          <div className="field">
            <label>
              Ambient temperature —{" "}
              <span className="mono">{(state?.one_wire?.ambient_c ?? 25).toFixed(2)} °C</span>
            </label>
            <input
              type="range"
              min={-55}
              max={125}
              step={0.0625}
              value={state?.one_wire?.ambient_c ?? 25}
              onChange={(e) => interact("temperature", Number(e.target.value))}
              style={{ width: "100%", accentColor: "var(--accent)" }}
            />
            <div className="row" style={{ marginTop: 6 }}>
              <select
                className="input"
                value={state?.one_wire?.resolution ?? Number(inst.props.resolution ?? 12)}
                onChange={(e) => {
                  const r = Number(e.target.value);
                  setProp("resolution", r);
                  interact("resolution", r);
                }}
              >
                {[9, 10, 11, 12].map((r) => (
                  <option key={r} value={r}>{r}-bit ({(93750 << (r - 9)) / 1000} ms)</option>
                ))}
              </select>
              <label className="check" style={{ whiteSpace: "nowrap" }}>
                <input
                  type="checkbox"
                  checked={Boolean(inst.props.crc_error)}
                  onChange={(e) => {
                    setProp("crc_error", e.target.checked);
                    interact("crc_error", e.target.checked ? 1 : 0);
                  }}
                />
                Invalid CRC
              </label>
            </div>
            {state?.one_wire && (
              <div className="kv" style={{ marginTop: 8 }}>
                <span className="k">ROM</span>
                <span className="v mono">{state.one_wire.rom}</span>
                <span className="k">last reading</span>
                <span className="v mono">{state.one_wire.temperature_c.toFixed(4)} °C</span>
                <span className="k">scratchpad</span>
                <span className="v mono">{state.one_wire.scratchpad.map((b) => b.toString(16).padStart(2, "0")).join(" ")}</span>
                <span className="k">CRC</span>
                <span className="v" style={{ color: state.one_wire.crc_ok ? "var(--green)" : "var(--red)" }}>
                  {state.one_wire.crc_ok ? "valid" : "invalid"}
                </span>
                <span className="k">conversion</span>
                <span className="v">{state.one_wire.conversion_ms} ms {state.one_wire.converting ? "· converting" : ""}</span>
                <span className="k">protocol</span>
                <span className="v">{state.one_wire.command} · {state.one_wire.phase}</span>
                <span className="k">bus devices</span>
                <span className="v">{state.one_wire.devices}</span>
              </div>
            )}
            <div className="dim" style={{ fontSize: 10.5, marginTop: 6, lineHeight: 1.5 }}>
              The program must bit-bang DQ. Changing the ambient value only enters the scratchpad on the next
              CONVERT T, exactly like the real DS18B20. A 4.7 kΩ pull-up on DQ is required.
            </div>
          </div>
        )}

        {model === "ssd1306" && (
          <div className="field">
            <label>Panel</label>
            <select
              className="input"
              value={Number(inst.props.height ?? man.sim?.params?.height ?? 64)}
              onChange={(e) => setProp("height", Number(e.target.value))}
            >
              <option value={64}>128 × 64</option>
              <option value={32}>128 × 32</option>
            </select>
          </div>
        )}

        {model === "ssd1306" && state?.protocol && (
          <div className="kv" style={{ marginTop: 10 }}>
            <span className="k">resolution</span>
            <span className="v">{state.protocol.width}×{state.protocol.height}</span>
            <span className="k">framebuffer</span>
            <span className="v">{state.protocol.value ?? 0} pixels</span>
            <span className="k">orientation</span>
            <span className="v">{state.protocol.inverted ? "inverted" : "normal"}</span>
            <span className="k">state</span>
            <span className="v">{state.protocol.detail}</span>
          </div>
        )}

        {model === "tm1638" && state?.protocol && (() => {
          const glyphs = state.protocol?.text ?? "";
          const dots = state.protocol?.values?.[1] ?? 0;
          const shown = Array.from({ length: 8 })
            .map((_, i) => `${glyphs[i] ?? " "}${dots & (1 << i) ? "." : ""}`)
            .join("")
            .trimEnd();
          return (
          <div className="field">
            <label>Display</label>
            <div className="tm-readout" aria-live="polite">{shown || "—"}</div>
            <label style={{ marginTop: 4 }}>Virtual keys</label>
            <div className="row wrap">
              {Array.from({ length: 8 }).map((_, i) => {
                const mask = state.protocol?.values?.[0] ?? 0;
                const down = (mask & (1 << i)) !== 0;
                return (
                  <button
                    key={i}
                    className={`btn sm${down ? " primary" : ""}`}
                    onPointerDown={() => interact("keys", down ? mask & ~(1 << i) : mask | (1 << i))}
                  >
                    K{i + 1}
                  </button>
                );
              })}
            </div>
            <div className="dim" style={{ fontSize: 10.5, marginTop: 6 }}>
              Keys are read by the real 0x42 scan command. DIO needs a pull-up (the module usually has one).
            </div>
            <div className="dim mono" style={{ fontSize: 10, marginTop: 4 }}>{state.protocol.detail}</div>
          </div>
          );
        })()}

        {model === "hc_sr04" && (
          <div className="field">
            <label>
              Distance —{" "}
              <span className="mono">
                {(state?.sensor?.value ?? 50).toFixed(1)} cm
              </span>
            </label>
            <input
              type="range"
              min={2}
              max={400}
              step={1}
              value={Math.round(state?.sensor?.value ?? 50)}
              onChange={(e) => interact("distance", Number(e.target.value))}
              style={{ width: "100%", accentColor: "var(--accent)" }}
            />
          </div>
        )}

        {model === "analog_sensor" && (
          <div className="field">
            <label>
              Sensor value — <span className="mono">{Math.round((state?.sensor?.value ?? 0.5) * 100)}%</span>
            </label>
            <input
              type="range"
              min={0}
              max={100}
              value={Math.round((state?.sensor?.value ?? 0.5) * 100)}
              onChange={(e) => interact("sensor", Number(e.target.value) / 100)}
              style={{ width: "100%", accentColor: "var(--accent)" }}
            />
          </div>
        )}

        {model === "rotary_encoder" && (
          <div className="field">
            <label>
              Position <span className="mono">{state?.rotary?.position ?? 0}</span> · A{" "}
              {state?.rotary?.a ? "1" : "0"} B {state?.rotary?.b ? "1" : "0"}
            </label>
            <div className="row">
              <button className="btn sm" onClick={() => interact("rotate", -1)}>
                ◀ Counter-clockwise
              </button>
              <button className="btn sm" onClick={() => interact("rotate", 1)}>
                Clockwise ▶
              </button>
            </div>
          </div>
        )}

        {model === "mpu6050" && (
          <>
            <div className="field">
              <label>Pitch — <span className="mono">{Math.round(state?.sensor?.value ?? 0)}°</span></label>
              <input type="range" min={-90} max={90} value={0} onChange={(e) => interact("tilt", Number(e.target.value))} />
            </div>
            <div className="field">
              <label>Roll — <span className="mono">{Math.round(state?.sensor?.value ?? 0)}°</span></label>
              <input type="range" min={-90} max={90} value={0} onChange={(e) => interact("roll", Number(e.target.value))} />
            </div>
          </>
        )}

        {(model === "servo" || model === "buzzer" || model === "stepper" || model === "inductor") && (
          <div className="kv" style={{ marginTop: 10 }}>
            {state?.servo && (
              <>
                <span className="k">angle</span>
                <span className="v">{state.servo.angle.toFixed(1)}°</span>
                <span className="k">pulse</span>
                <span className="v">{state.servo.pulse_ms.toFixed(2)} ms</span>
              </>
            )}
            {state?.buzzer && (
              <>
                <span className="k">sound</span>
                <span className="v">{state.buzzer.on ? "on" : "off"}</span>
                <span className="k">frequency</span>
                <span className="v">{state.buzzer.frequency.toFixed(0)} Hz</span>
              </>
            )}
            {state?.stepper && (
              <>
                <span className="k">position</span>
                <span className="v">{state.stepper.position}</span>
                <span className="k">angle</span>
                <span className="v">{state.stepper.angle.toFixed(1)}°</span>
              </>
            )}
            {state?.inductor && (
              <>
                <span className="k">current</span>
                <span className="v">{state.inductor.current_ma.toFixed(2)} mA</span>
              </>
            )}
          </div>
        )}

        {state?.digital && !state.digital.outputs?.length && model !== "logic_input" && (
          <div className="kv" style={{ marginTop: 10 }}>
            {state.digital.value !== undefined && (
              <>
                <span className="k">value</span>
                <span className="v">{state.digital.value}</span>
              </>
            )}
            {state.digital.clock_hz !== undefined && (
              <>
                <span className="k">frequency</span>
                <span className="v">{state.digital.clock_hz.toFixed(1)} Hz</span>
              </>
            )}
          </div>
        )}

        {state?.protocol && (
          <div className="kv" style={{ marginTop: 10 }}>
            <span className="k">device</span>
            <span className="v">{state.protocol.kind}</span>
            {state.protocol.address !== undefined && (
              <>
                <span className="k">address</span>
                <span className="v">0x{state.protocol.address.toString(16)}</span>
              </>
            )}
            {state.protocol.value !== undefined && (
              <>
                <span className="k">value</span>
                <span className="v">{state.protocol.value}</span>
              </>
            )}
            {state.protocol.detail && (
              <>
                <span className="k">state</span>
                <span className="v">{state.protocol.detail}</span>
              </>
            )}
          </div>
        )}

        {state?.protocol?.text && model !== "tm1638" && (
          <pre
            style={{
              marginTop: 8,
              padding: 8,
              background: "#111519",
              border: "1px solid #2a313a",
              fontFamily: "var(--mono)",
              fontSize: 11,
              whiteSpace: "pre-wrap",
            }}
          >
            {state.protocol.text}
          </pre>
        )}

        {model === "capacitor" && (
          <>
            <div className="kv" style={{ marginTop: 10 }}>
              <span className="k">voltage</span>
              <span className="v">{state?.capacitor ? fmtV(state.capacitor.voltage) : "not running"}</span>
              <span className="k">charge</span>
              <span className="v">
                {state?.capacitor
                  ? `${(state.capacitor.charge_c * 1e6).toFixed(2)} µC`
                  : "—"}
              </span>
              <span className="k">solver</span>
              <span className="v">ngspice (hybrid)</span>
            </div>
            <div className="field">
              <label>Capacitance (µF)</label>
              <input
                className="input"
                type="number"
                min={0.001}
                step={0.1}
                value={(
                  Number(inst.props.farads ?? man.sim?.params?.farads ?? 0.1) * 1e6
                ).toFixed(3)}
                onChange={(e) => setProp("farads", Math.max(1e-9, Number(e.target.value) / 1e6))}
              />
            </div>
            <div className="row wrap" style={{ marginTop: 6 }}>
              {[
                ["100 nF", 1e-7],
                ["1 µF", 1e-6],
                ["10 µF", 1e-5],
                ["100 µF", 1e-4],
              ].map(([label, v]) => (
                <button key={String(label)} className="btn sm" onClick={() => setProp("farads", v as number)}>
                  {label}
                </button>
              ))}
            </div>
          </>
        )}

        {model === "diode" && (
          <div className="kv" style={{ marginTop: 10 }}>
            <span className="k">voltage</span>
            <span className="v">{state?.diode ? fmtV(state.diode.voltage) : "not running"}</span>
            <span className="k">current</span>
            <span className="v">{state?.diode ? `${state.diode.current_ma.toFixed(2)} mA` : "—"}</span>
            <span className="k">model</span>
            <span className="v">{String(man.sim?.params?.model_name ?? "generic")}</span>
          </div>
        )}

        {model === "npn" && (
          <div className="kv" style={{ marginTop: 10 }}>
            <span className="k">model</span>
            <span className="v">{String(man.sim?.params?.model_name ?? "NPN")}</span>
            <span className="k">solver</span>
            <span className="v">ngspice (hybrid)</span>
          </div>
        )}

        {model === "potentiometer" && (
          <>
            <div className="field">
              <label>
                Wiper position — <span className="mono">{Math.round((state?.pot?.position ?? 0.5) * 100)}%</span>
              </label>
              <input
                type="range"
                min={0}
                max={100}
                value={Math.round((state?.pot?.position ?? 0.5) * 100)}
                onChange={(e) => setPot(inst.id, Number(e.target.value) / 100)}
                style={{ width: "100%", accentColor: "var(--accent)" }}
              />
            </div>
            <div className="row wrap" style={{ marginTop: 4 }}>
              {[1000, 10000, 100000].map((v) => (
                <button key={v} className="btn sm" onClick={() => setProp("ohms", v)}>
                  {v >= 1000 ? `${v / 1000}k` : v}
                </button>
              ))}
            </div>
          </>
        )}

        {model === "signal-generator" && (
          <>
            <div className="field">
              <label>Waveform</label>
              <select
                className="input"
                value={String(inst.props.waveform ?? man.sim?.params?.waveform ?? "sine")}
                onChange={(e) => setProp("waveform", e.target.value)}
              >
                {["sine", "square", "triangle", "sawtooth", "pulse", "dc"].map((w) => (
                  <option key={w} value={w}>
                    {w}
                  </option>
                ))}
              </select>
            </div>
            <div className="row" style={{ gap: 6 }}>
              <div className="field" style={{ flex: 1 }}>
                <label>Frequency (Hz)</label>
                <input
                  className="input"
                  type="number"
                  min={0.001}
                  step={1}
                  value={Number(inst.props.frequency ?? man.sim?.params?.frequency ?? 10)}
                  onChange={(e) => setProp("frequency", Math.max(0.001, Number(e.target.value)))}
                />
              </div>
              <div className="field" style={{ flex: 1 }}>
                <label>Amplitude (V)</label>
                <input
                  className="input"
                  type="number"
                  step={0.1}
                  value={Number(inst.props.amplitude ?? man.sim?.params?.amplitude ?? 2)}
                  onChange={(e) => setProp("amplitude", Number(e.target.value))}
                />
              </div>
            </div>
            <div className="row" style={{ gap: 6 }}>
              <div className="field" style={{ flex: 1 }}>
                <label>Offset (V)</label>
                <input
                  className="input"
                  type="number"
                  step={0.1}
                  value={Number(inst.props.offset ?? man.sim?.params?.offset ?? 0)}
                  onChange={(e) => setProp("offset", Number(e.target.value))}
                />
              </div>
              <div className="field" style={{ flex: 1 }}>
                <label>Duty</label>
                <input
                  className="input"
                  type="number"
                  min={0.01}
                  max={0.99}
                  step={0.05}
                  value={Number(inst.props.duty ?? man.sim?.params?.duty ?? 0.5)}
                  onChange={(e) => setProp("duty", Math.max(0.01, Math.min(0.99, Number(e.target.value))))}
                />
              </div>
            </div>
            <div className="dim" style={{ fontSize: 10.5, marginTop: 6 }}>
              Sampled by the analog engine at ~2 ms; suitable for signals up to a few hundred Hz.
            </div>
          </>
        )}

        {model === "led" && state?.led && (
          <div className="kv" style={{ marginTop: 10 }}>
            <span className="k">brightness</span>
            <span className="v">{Math.round(state.led.brightness * 100)}%</span>
            <span className="k">current</span>
            <span className="v">{state.led.current_ma.toFixed(2)} mA</span>
            <span className="k">Vf</span>
            <span className="v">{state.led.voltage.toFixed(2)} V</span>
            <span className="k">duty</span>
            <span className="v">{Math.round(state.led.duty * 100)}%</span>
          </div>
        )}

        {model === "motor" && state?.motor && (
          <div className="kv" style={{ marginTop: 10 }}>
            <span className="k">speed</span>
            <span className="v">{Math.round(state.motor.speed * 100)}%</span>
            <span className="k">direction</span>
            <span className="v">
              {state.motor.direction === 0 ? "stopped" : state.motor.direction > 0 ? "forward →" : "reverse ←"}
            </span>
            <span className="k">voltage</span>
            <span className="v">{fmtV(state.motor.voltage)}</span>
            <span className="k">current</span>
            <span className="v">{state.motor.current_ma.toFixed(0)} mA</span>
          </div>
        )}

        {model === "l293d" && state?.driver && (
          <div className="kv" style={{ marginTop: 10 }}>
            <span className="k">VM</span>
            <span className={`v ${state.driver.supply_ok ? "" : "muted"}`}>
              {fmtV(state.driver.vm_v)} {state.driver.supply_ok ? "" : "(unpowered)"}
            </span>
            <span className="k">OUT1 / OUT2</span>
            <span className="v">
              {fmtV(state.driver.out1)} / {fmtV(state.driver.out2)}
            </span>
            <span className="k">OUT3 / OUT4</span>
            <span className="v">
              {fmtV(state.driver.out3)} / {fmtV(state.driver.out4)}
            </span>
          </div>
        )}
      </div>

      <div className="insp-section">
        <div className="insp-head">
          <span className="section-title">Connections</span>
          <span className="count">{pins.length} pins</span>
        </div>
        <div className="pins-list">
          {pins.slice(0, 24).map((t) => {
            const net = pinVoltage(project, snap, inst, t.id);
            const v = net?.voltage ?? null;
            const cls = v === null ? "" : v > 1.65 ? "high" : v < 1.0 ? "low" : "float";
            const wired = project.wires.some(
              (w) =>
                (w.a.component === inst.id && w.a.terminal === t.id) ||
                (w.b.component === inst.id && w.b.terminal === t.id)
            );
            return (
              <div className="pin-row" key={t.id}>
                <span className="pin-name" title={t.name}>
                  <span className={`dotpin ${cls}`} />
                  {t.label || t.id}
                  {!wired && <span className="dim"> ·open</span>}
                </span>
                <span className="pin-volt">{net ? `net ${net.id}` : "—"}</span>
                <span className="pin-volt">{v === null ? "—" : fmtV(v)}</span>
              </div>
            );
          })}
        </div>
      </div>

      <div className="insp-section">
        <div className="section-title" style={{ marginBottom: 6 }}>
          About this part
        </div>
        <div className="muted" style={{ fontSize: 11.5, lineHeight: 1.55 }}>
          {man.description || "No description."}
        </div>
        {man.source && (
          <div className="dim" style={{ fontSize: 10.5, marginTop: 8, lineHeight: 1.5 }}>
            Artwork: {man.source.provider || "Fritzing"}
            {man.source.author ? ` · ${man.source.author}` : ""}
            <br />
            {man.source.license || "see THIRD_PARTY.md"}
            {man.source.part_file ? ` · ${man.source.part_file}` : ""}
          </div>
        )}
      </div>
    </>
  );
}

function WireInspector() {
  const project = useStore((s) => s.project)!;
  const snap = useStore((s) => s.snapshot);
  const sel = useStore((s) => s.selection);
  const setColor = useStore((s) => s.setWireColor);
  const del = useStore((s) => s.deleteSelection);
  const wire = project.wires.find((w) => w.id === sel.wires[0]);
  if (!wire) return null;
  const net = snap?.net_of[`${wire.a.component}/${wire.a.terminal}`];
  const info = net !== undefined ? snap?.nets.find((n) => n.id === net) : undefined;
  const label = (ep: typeof wire.a) => {
    const c = project.components.find((x) => x.id === ep.component);
    return `${c?.label ?? ep.component} · ${ep.terminal}`;
  };
  return (
    <div className="insp-section">
      <div className="insp-head">
        <div>
          <div className="insp-title">Jumper wire</div>
          <div className="insp-sub">{wire.id}</div>
        </div>
        <button className="btn sm danger" onClick={del}>
          <Icon name="trash" size={12} />
        </button>
      </div>
      <div className="kv">
        <span className="k">from</span>
        <span className="v">{label(wire.a)}</span>
        <span className="k">to</span>
        <span className="v">{label(wire.b)}</span>
        <span className="k">net</span>
        <span className="v">{net !== undefined ? `#${net}` : "—"}</span>
        <span className="k">voltage</span>
        <span className="v">{info ? fmtV(info.voltage) : "—"}</span>
        <span className="k">nodes</span>
        <span className="v">{info?.members ?? "—"}</span>
      </div>
      <div className="field">
        <label>Net label</label>
        <input
          className="input"
          placeholder="e.g. VREF, CLK, NODE_A"
          value={project.schematic?.net_labels?.[`${wire.a.component}/${wire.a.terminal}`] ?? ""}
          onChange={(e) => useStore.getState().setNetLabel(`${wire.a.component}/${wire.a.terminal}`, e.target.value)}
        />
      </div>
      <div className="field">
        <label>Colour</label>
        <div className="row wrap">
          {["#3fb950", "#e5534b", "#4c8dff", "#f2b544", "#b79cff", "#9aa4b1", "#e8e8e8"].map((c) => (
            <button
              key={c}
              onClick={() => setColor(wire.id, c)}
              style={{
                width: 20,
                height: 20,
                borderRadius: 10,
                background: c,
                border: wire.color === c ? "2px solid #fff" : "2px solid transparent",
                padding: 0,
              }}
              title={c}
            />
          ))}
        </div>
      </div>
      {info?.drivers && info.drivers.length > 0 && (
        <div style={{ marginTop: 10 }}>
          <div className="section-title" style={{ marginBottom: 4 }}>
            Why this net is at {info.voltage.toFixed(2)} V
          </div>
          <ul style={{ margin: 0, paddingLeft: 16, color: "var(--muted)", fontSize: 11, lineHeight: 1.55 }}>
            {info.drivers.map((d) => (
              <li key={d}>{d}</li>
            ))}
          </ul>
        </div>
      )}
      <div className="dim" style={{ fontSize: 10.5, marginTop: 10 }}>
        This wire is an electrical connection in the netlist, not a decorative line. Deleting it
        changes the circuit.
      </div>
    </div>
  );
}

export function Inspector() {
  const project = useStore((s) => s.project);
  const manifests = useStore((s) => s.manifests);
  const snap = useStore((s) => s.snapshot);
  const sel = useStore((s) => s.selection);
  const tab = useStore((s) => s.rightTab);
  const setTab = useStore((s) => s.setRightTab);
  const [saveName, setSaveName] = useState("");

  const selectedComp = sel.components.length === 1 ? project?.components.find((c) => c.id === sel.components[0]) : undefined;
  const man = selectedComp ? manifests[selectedComp.part] : undefined;

  const errors = snap?.diagnostics.filter((d) => d.severity === "error").length ?? 0;
  const warnings = snap?.diagnostics.filter((d) => d.severity === "warning").length ?? 0;

  const stats = useMemo(() => {
    const parts = project?.components.length ?? 0;
    const wires = project?.wires.length ?? 0;
    const simulatable = project?.components.filter((c) => manifests[c.part]?.sim).length ?? 0;
    return { parts, wires, simulatable };
  }, [project, manifests]);

  return (
    <aside className="rightbar">
      <div className="right-tabs">
        <button className={`tab${tab === "inspector" ? " active" : ""}`} onClick={() => setTab("inspector")}>
          Inspector
        </button>
        <button className={`tab${tab === "project" ? " active" : ""}`} onClick={() => setTab("project")}>
          Project
        </button>
      </div>
      <div className="right-body">
        {tab === "project" && (
          <>
            <div className="insp-section">
              <div className="insp-title" style={{ marginBottom: 8 }}>
                Circuit
              </div>
              <div className="kv">
                <span className="k">components</span>
                <span className="v">{stats.parts}</span>
                <span className="k">simulated</span>
                <span className="v">{stats.simulatable}</span>
                <span className="k">wires</span>
                <span className="v">{stats.wires}</span>
                <span className="k">errors</span>
                <span className="v" style={{ color: errors ? "var(--red)" : undefined }}>
                  {errors}
                </span>
                <span className="k">warnings</span>
                <span className="v" style={{ color: warnings ? "var(--amber)" : undefined }}>
                  {warnings}
                </span>
              </div>
            </div>
            <div className="insp-section">
              <div className="section-title" style={{ marginBottom: 8 }}>
                Description
              </div>
              <textarea
                className="input"
                style={{ height: 76, padding: 6, resize: "vertical" }}
                value={project?.meta.description ?? ""}
                onChange={(e) =>
                  useStore.getState().mutate((p) => {
                    p.meta.description = e.target.value;
                  }, { history: false })
                }
              />
              <div className="field">
                <label>Save as</label>
                <div className="row">
                  <input
                    className="input"
                    value={saveName}
                    placeholder={project?.meta.name || "My circuit"}
                    onChange={(e) => setSaveName(e.target.value)}
                  />
                  <button
                    className="btn sm"
                    onClick={() => {
                      void useStore.getState().saveAs(saveName.trim() || project?.meta.name || "Project");
                      setSaveName("");
                    }}
                  >
                    <Icon name="save" size={12} /> Save
                  </button>
                </div>
              </div>
              <div className="row wrap" style={{ marginTop: 8 }}>
                <button className="btn sm" onClick={() => useStore.getState().exportSource()}>
                  <Icon name="download" size={12} /> C sources (ZIP)
                </button>
                <button className="btn sm" onClick={() => useStore.getState().exportReport()}>
                  <Icon name="download" size={12} /> Lab report (ZIP)
                </button>
              </div>
            </div>
            <div className="insp-section">
              <div className="section-title" style={{ marginBottom: 8 }}>
                Build & run
              </div>
              <div className="field">
                <label>Mode</label>
                <select
                  className="input"
                  value={project?.source.build?.mode ?? "auto"}
                  onChange={(e) =>
                    useStore.getState().mutate((p) => {
                      p.source.build ??= { mode: "auto", build_command: "", run_command: "", args: [], stdin: "", workdir: "" };
                      p.source.build.mode = e.target.value;
                    }, { history: true })
                  }
                >
                  <option value="auto">Auto: compile all C/C++ files</option>
                  <option value="commands">Commands: Makefile / Bash workflow</option>
                </select>
              </div>
              {(project?.source.build?.mode ?? "auto") === "commands" && (
                <>
                  <div className="field">
                    <label>Build command</label>
                    <input className="input" value={project?.source.build?.build_command ?? ""} placeholder="make prg"
                      onChange={(e) => useStore.getState().mutate((p) => { p.source.build ??= { mode: "commands", build_command: "", run_command: "", args: [], stdin: "", workdir: "" }; p.source.build.build_command = e.target.value; }, { history: false })} />
                  </div>
                  <div className="field">
                    <label>Run command</label>
                    <input className="input" value={project?.source.build?.run_command ?? ""} placeholder="./run.sh"
                      onChange={(e) => useStore.getState().mutate((p) => { p.source.build ??= { mode: "commands", build_command: "", run_command: "", args: [], stdin: "", workdir: "" }; p.source.build.run_command = e.target.value; }, { history: false })} />
                  </div>
                  <div className="field">
                    <label>Arguments (one per line)</label>
                    <textarea className="input" style={{ height: 44, padding: 6, fontFamily: "var(--mono)", fontSize: 11 }}
                      value={(project?.source.build?.args ?? []).join("\n")}
                      onChange={(e) => useStore.getState().mutate((p) => { p.source.build ??= { mode: "commands", build_command: "", run_command: "", args: [], stdin: "", workdir: "" }; p.source.build.args = e.target.value.split("\n").filter(Boolean); }, { history: false })} />
                  </div>
                  <div className="field">
                    <label>Working directory</label>
                    <input className="input" value={project?.source.build?.workdir ?? ""} placeholder="project root"
                      onChange={(e) => useStore.getState().mutate((p) => { p.source.build ??= { mode: "commands", build_command: "", run_command: "", args: [], stdin: "", workdir: "" }; p.source.build.workdir = e.target.value; }, { history: false })} />
                  </div>
                  <div className="field">
                    <label>Standard input</label>
                    <textarea className="input" style={{ height: 54, padding: 6, fontFamily: "var(--mono)", fontSize: 11 }}
                      value={project?.source.build?.stdin ?? ""}
                      onChange={(e) => useStore.getState().mutate((p) => { p.source.build ??= { mode: "commands", build_command: "", run_command: "", args: [], stdin: "", workdir: "" }; p.source.build.stdin = e.target.value; }, { history: false })} />
                  </div>
                </>
              )}
              <div className="dim" style={{ fontSize: 10.5, lineHeight: 1.5, marginTop: 6 }}>
                Commands run inside the sandbox with the project files at <code>/work/project</code> and the virtual
                WiringPi at <code>/wiringpi</code>. The same sources build unchanged on a real Pi.
              </div>
              {!project?.robot && (
                <button className="btn sm" style={{ marginTop: 8 }} onClick={() => void useStore.getState().loadSmartRobotPreset()}>
                  Load Smart Robot preset
                </button>
              )}
            </div>
            <div className="insp-section">
              <div className="section-title" style={{ marginBottom: 8 }}>
                Simulation
              </div>
              <div className="kv">
                <span className="k">mode</span>
                <span className="v">{snap?.analog ? "hybrid analog (ngspice)" : "digital"}</span>
                <span className="k">analog backend</span>
                <span className="v">
                  {snap?.analog ? (snap.analog_available ? "ready" : "unavailable") : "not required"}
                </span>
                <span className="k">board</span>
                <span className="v">{project?.board?.model ?? "rpi4b"}</span>
                <span className="k">logic level</span>
                <span className="v">{project?.sim.vdd.toFixed(1)} V</span>
                <span className="k">solver</span>
                <span className="v">nodal, quasi-static</span>
                <span className="k">scheduler</span>
                <span className="v">event driven</span>
                <span className="k">sandbox</span>
                <span className="v">bubblewrap</span>
              </div>
              <div className="dim" style={{ fontSize: 10.5, marginTop: 8, lineHeight: 1.5 }}>
                {snap?.analog
                  ? "The electrical network is solved by ngspice in segmented transient mode; GPIO thresholds, pulls and interrupts stay in the digital engine."
                  : "Logic-level simulation. Add a capacitor, diode, transistor, potentiometer or signal generator to enable the ngspice hybrid solver."}
              </div>
            </div>
          </>
        )}
        {tab === "inspector" && (
          <>
            {selectedComp && man ? (
              <ComponentInspector inst={selectedComp} man={man} project={project!} />
            ) : sel.wires.length === 1 ? (
              <WireInspector />
            ) : (
              <div className="insp-empty">
                <div style={{ color: "var(--text-soft)", fontWeight: 600, marginBottom: 6 }}>
                  Nothing selected
                </div>
                Select a component or a wire to inspect its properties and live electrical state.
                <div className="sep" />
                <div className="kv">
                  <span className="k">components</span>
                  <span className="v">{stats.parts}</span>
                  <span className="k">wires</span>
                  <span className="v">{stats.wires}</span>
                  <span className="k">numbering</span>
                  <span className="v">{snap?.numbering ?? "not selected"}</span>
                </div>
                <div className="sep" />
                <div className="dim" style={{ lineHeight: 1.6 }}>
                  Drag parts from the library, drag from a pin to another pin to wire them, then press
                  Run. Click a push button to press it while the program runs.
                </div>
              </div>
            )}
          </>
        )}
      </div>
    </aside>
  );
}
