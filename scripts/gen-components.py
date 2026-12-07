#!/usr/bin/env python3
"""Generate PiBench component manifests and SVG artwork.

The hand-imported Fritzing parts are kept as-is.  Components added by PiBench
are generated from a small declarative description so that the artwork,
terminal coordinates and simulation metadata cannot drift apart.  Running the
script is idempotent and appends missing entries to library.json.

Usage:  python3 scripts/gen-components.py
"""
from __future__ import annotations

import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LIB = ROOT / "assets" / "components"


def esc(s: str) -> str:
    return (
        s.replace("&", "&amp;")
        .replace("<", "&lt;")
        .replace(">", "&gt;")
        .replace('"', "&quot;")
    )


def svg(width: float, height: float, body: str) -> str:
    return (
        f'<?xml version="1.0" encoding="utf-8"?>\n'
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" '
        f'viewBox="0 0 {width} {height}">\n'
        f'<g stroke-linecap="round" stroke-linejoin="round">\n{body}\n</g>\n</svg>\n'
    )


def leg(x1, y1, x2, y2, w=2.6):
    return (
        f'<line x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}" '
        f'stroke="#8C8C8C" stroke-width="{w}"/>'
    )


def pin(x, y, r=1.6):
    return f'<circle cx="{x}" cy="{y}" r="{r}" fill="#d8d8d8" stroke="#555" stroke-width="0.6"/>'


def text(x, y, s, size=8, anchor="middle", fill="#e6e6e6", weight="600"):
    return (
        f'<text x="{x}" y="{y}" font-family="DejaVu Sans, Arial, sans-serif" '
        f'font-size="{size}" font-weight="{weight}" text-anchor="{anchor}" '
        f'fill="{fill}">{esc(s)}</text>'
    )


def rect(x, y, w, h, fill="#2b3138", stroke="#8a949e", r=3, sw=1.4):
    return (
        f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}" '
        f'fill="{fill}" stroke="{stroke}" stroke-width="{sw}"/>'
    )


def write_part(
    part_id: str,
    name: str,
    category: str,
    keywords: list[str],
    description: str,
    width: float,
    height: float,
    body_px: list[float] | None,
    terminals: list[dict],
    sim: dict,
    properties: dict | None = None,
    pin_types: dict | None = None,
    parameters: list[dict] | None = None,
    schematic: dict | None = None,
    buses: list[list[str]] | None = None,
    body_svg: str = "",
):
    d = LIB / part_id
    d.mkdir(parents=True, exist_ok=True)
    term_svg = []
    for t in terminals:
        x, y = t["x"], t["y"]
        # legs point outwards; the terminal anchor is the outer end
        if t.get("side") == "left":
            term_svg.append(leg(x, y, x + 10, y))
        elif t.get("side") == "right":
            term_svg.append(leg(x, y, x - 10, y))
        elif t.get("side") == "top":
            term_svg.append(leg(x, y, x, y + 10))
        elif t.get("side") == "bottom":
            term_svg.append(leg(x, y, x, y - 10))
        term_svg.append(pin(x, y))
    (d / "part.svg").write_text(svg(width, height, "\n".join([body_svg] + term_svg)))
    clean_terms = []
    for t in terminals:
        clean_terms.append({k: v for k, v in t.items() if k != "side"})
    man = {
        "id": part_id,
        "name": name,
        "category": category,
        "keywords": keywords,
        "description": description,
        "image": f"{part_id}/part.svg",
        "width": width,
        "height": height,
        "body": body_px or [width / 2, height / 2],
        "terminals": clean_terms,
        "buses": buses or [],
        "sim": sim,
        "properties": properties or {},
        "source": {
            "provider": "PiBench",
            "part_file": f"{part_id}.svg",
            "author": "PiBench contributors",
            "license": "GPL-3.0-or-later",
            "url": "https://gitlab.com/simolorotor/pibench",
        },
        "capability": "validated",
    }
    if pin_types:
        man["pin_types"] = pin_types
    if parameters:
        man["parameters"] = parameters
    if schematic:
        man["schematic"] = schematic
    (d / "component.json").write_text(json.dumps(man, indent=2) + "\n")
    return {
        "id": part_id,
        "name": name,
        "category": category,
        "keywords": keywords,
        "image": f"{part_id}/part.svg",
        "simulatable": True,
        "path": f"{part_id}/component.json",
    }


def param(key, label, default, minimum=None, maximum=None, unit="", kind="number", choices=None):
    p = {"key": key, "label": label, "kind": kind, "default": default, "unit": unit}
    if minimum is not None:
        p["min"] = minimum
    if maximum is not None:
        p["max"] = maximum
    if choices:
        p["choices"] = choices
    return p


def gate_part(gate: str, inputs: int, name: str, shape: str, width=80, height=None):
    height = height or max(56, 28 + 16 * inputs)
    cx, cy = width / 2, height / 2
    body = rect(24, 8, width - 44, height - 16, fill="#252b31")
    body += text(cx - 4, cy + 4, shape, 12)
    terms = []
    for i in range(inputs):
        y = 18 + i * ((height - 36) / max(1, inputs - 1)) if inputs > 1 else cy
        terms.append({"id": f"in{i+1}", "label": str(i + 1), "name": f"input {i+1}", "x": 4, "y": y, "kind": "pin", "side": "left"})
    terms.append({"id": "out", "label": "Y", "name": "output", "x": width - 4, "y": cy, "kind": "pin", "side": "right"})
    return write_part(
        f"gate-{gate}-{inputs}",
        name,
        "Digital logic",
        [gate, "gate", "logic", "cmos", "74hc"],
        f"{name}. Inputs are read from the connected nets; the output drives its net with a 25 ohm CMOS-style output. Floating inputs produce an undefined output.",
        width,
        height,
        [cx, cy],
        terms,
        {"model": "logic_gate", "params": {"gate": gate, "inputs": inputs}},
        {"family": "Logic gate", "inputs": str(inputs), "technology": "CMOS"},
        {f"in{i+1}": "input" for i in range(inputs)} | {"out": "output"},
        [param("inputs", "Inputs", inputs, 1, 8)],
        {"shape": "gate", "width": 40, "height": 30, "label": shape},
    )


def dip_part(
    part_id,
    name,
    category,
    keywords,
    description,
    sim,
    left: list[tuple[str, str]],
    right: list[tuple[str, str]],
    properties=None,
    pin_types=None,
    parameters=None,
    schematic=None,
    width=150,
):
    rows = max(len(left), len(right))
    height = max(90, 28 + rows * 16)
    inner_x, inner_w = 22, width - 44
    body = rect(inner_x, 10, inner_w, height - 20, fill="#1d2126")
    body += f'<circle cx="26" cy="16" r="2" fill="#666"/>'
    body += text(width / 2, 26, name.split("(")[0].strip(), 7)
    terms = []
    for i, (tid, label) in enumerate(left):
        y = 22 + i * 16
        terms.append({"id": tid, "label": label, "name": label, "x": 6, "y": y, "kind": "pin", "side": "left"})
        body += text(inner_x + 3, y + 2.5, label, 5.5, anchor="start", fill="#c9ced4")
    for i, (tid, label) in enumerate(right):
        y = 22 + i * 16
        terms.append({"id": tid, "label": label, "name": label, "x": width - 6, "y": y, "kind": "pin", "side": "right"})
        body += text(width - inner_x - 3, y + 2.5, label, 5.5, anchor="end", fill="#c9ced4")
    return write_part(
        part_id,
        name,
        category,
        keywords,
        description,
        width,
        height,
        [width / 2, height / 2],
        terms,
        sim,
        properties or {"family": "Integrated circuit", "package": "DIP"},
        pin_types,
        parameters,
        schematic or {"shape": "ic", "width": 60, "height": 50, "label": name.split("(")[0].strip()},
    )


def module_part(
    part_id,
    name,
    category,
    keywords,
    description,
    sim,
    pins: list[tuple[str, str]],
    properties=None,
    pin_types=None,
    parameters=None,
    schematic=None,
    width=110,
    height=120,
    style="module",
):
    body_x, body_w = 10, width - 20
    body_top, body_h = 8, height - 44
    body = rect(body_x, body_top, body_w, body_h, fill="#20262c")
    body += text(width / 2, body_top + 18, name.split("(")[0].strip(), 7)
    if style == "display":
        body += rect(width / 2 - 26, body_top + 26, 52, 38, fill="#0c0f12", stroke="#444")
        body += text(width / 2, body_top + 55, "8.8.8.", 16, fill="#5a2a2a")
    elif style == "sensor":
        body += f'<circle cx="{width/2}" cy="{body_top+36}" r="18" fill="#2b3138" stroke="#6a737c"/>'
        body += f'<circle cx="{width/2}" cy="{body_top+36}" r="9" fill="#15181c"/>'
    terms = []
    n = len(pins)
    for i, (tid, label) in enumerate(pins):
        x = 14 + i * ((width - 28) / max(1, n - 1)) if n > 1 else width / 2
        y = height - 8
        terms.append({"id": tid, "label": label, "name": label, "x": x, "y": y, "kind": "pin", "side": "bottom"})
        body += text(x, body_top + body_h - 6, label, 5, fill="#c9ced4")
    return write_part(
        part_id,
        name,
        category,
        keywords,
        description,
        width,
        height,
        [width / 2, body_top + body_h / 2],
        terms,
        sim,
        properties or {"family": "Module"},
        pin_types,
        parameters,
        schematic or {"shape": "module", "width": 50, "height": 40, "label": name.split("(")[0].strip()},
    )


def passive_2pin(part_id, name, category, keywords, description, sim, props, length=64, label="", ids=("a", "b")):
    w, h = length, 26
    body = rect(14, 8, w - 28, 10, fill="#6b4b3a")
    body += text(w / 2, 22, label, 6, fill="#d9c8bf")
    terms = [
        {"id": ids[0], "label": "1", "name": "pin 1", "x": 4, "y": 13, "kind": "pin", "side": "left"},
        {"id": ids[1], "label": "2", "name": "pin 2", "x": w - 4, "y": 13, "kind": "pin", "side": "right"},
    ]
    return write_part(
        part_id, name, category, keywords, description, w, h, [w / 2, 13], terms, sim, props,
        {ids[0]: "passive", ids[1]: "passive"}, [], {"shape": "two_pin", "width": 30, "height": 12, "label": label},
    )


def main():
    entries = []
    # ------------------------------------------------------------ gates
    for gate, shape, name in [
        ("and", "AND", "AND gate"),
        ("or", "OR", "OR gate"),
        ("nand", "NAND", "NAND gate"),
        ("nor", "NOR", "NOR gate"),
        ("xor", "XOR", "XOR gate"),
        ("xnor", "XNOR", "XNOR gate"),
        ("not", "NOT", "NOT gate (inverter)"),
        ("buffer", "BUF", "Buffer"),
        ("schmitt", "SCH", "Schmitt trigger inverter"),
    ]:
        for n in ([1] if gate in ("not", "buffer", "schmitt") else [2, 3, 4]):
            entries.append(gate_part(gate, n, f"{name} ({n} input{'s' if n > 1 else ''})", shape))

    # ------------------------------------------------------ interactive
    entries.append(write_part(
        "logic-input", "Logic input switch", "Digital logic", ["logic", "input", "switch", "source"],
        "Interactive single-bit logic source. Toggle it while the program runs; it drives its output net HIGH or LOW.",
        70, 46, [35, 23],
        [{"id": "out", "label": "Y", "name": "output", "x": 66, "y": 23, "kind": "pin", "side": "right"}],
        {"model": "logic_input", "params": {}},
        {"family": "Logic source", "states": "LOW/HIGH"},
        {"out": "output"}, [], {"shape": "input", "width": 20, "height": 20, "label": "IN"},
        body_svg=rect(12, 8, 40, 30) + text(32, 27, "IN", 10),
    ))
    entries.append(write_part(
        "logic-probe", "Logic probe", "Digital logic", ["logic", "probe", "indicator", "monitor"],
        "Read-only logic probe. Shows the level of the connected net (HIGH, LOW or floating).",
        56, 46, [28, 23],
        [{"id": "in", "label": "Y", "name": "input", "x": 4, "y": 23, "kind": "pin", "side": "left"}],
        {"model": "logic_probe", "params": {}},
        {"family": "Indicator"},
        {"in": "input"}, [], {"shape": "probe", "width": 18, "height": 18, "label": "P"},
        body_svg=rect(20, 8, 28, 30) + f'<circle cx="34" cy="23" r="8" fill="#20301f" stroke="#567"/>',
    ))
    entries.append(write_part(
        "clock-generator", "Clock generator", "Digital logic", ["clock", "oscillator", "square", "timing"],
        "Free-running digital clock. The engine advances it in real simulation time; frequency is editable.",
        84, 52, [42, 26],
        [{"id": "out", "label": "CLK", "name": "clock output", "x": 80, "y": 26, "kind": "pin", "side": "right"}],
        {"model": "clock", "params": {"frequency": 10.0}},
        {"family": "Clock", "output": "CMOS"},
        {"out": "output"},
        [param("frequency", "Frequency", 10.0, 0.01, 1000000.0, "Hz")],
        {"shape": "clock", "width": 24, "height": 20, "label": "CLK"},
        body_svg=rect(10, 8, 52, 36) + f'<path d="M18 32 h8 v-14 h10 v14 h10 v-14 h8" fill="none" stroke="#7fd18a" stroke-width="2"/>' + text(40, 20, "CLK", 6),
    ))

    # ------------------------------------------------- combinational
    entries.append(write_part(
        "mux-4", "4:1 multiplexer", "Digital logic", ["mux", "multiplexer", "selector", "74hc153"],
        "4:1 multiplexer. Inputs in0..in3, two select lines, one output. Floating selects give an undefined output.",
        92, 96, [46, 48],
        [{"id": f"in{i}", "label": f"I{i}", "name": f"input {i}", "x": 4, "y": 18 + i * 16, "kind": "pin", "side": "left"} for i in range(4)]
        + [{"id": f"s{i}", "label": f"S{i}", "name": f"select {i}", "x": 4, "y": 84 + i * 12, "kind": "pin", "side": "left"} for i in range(2)]
        + [{"id": "out", "label": "Y", "name": "output", "x": 88, "y": 48, "kind": "pin", "side": "right"}],
        {"model": "mux", "params": {"select_bits": 2}},
        {"family": "Multiplexer", "channels": "4:1"},
        {f"in{i}": "input" for i in range(4)} | {"s0": "input", "s1": "input", "out": "output"},
        [], {"shape": "ic", "width": 50, "height": 50, "label": "MUX"},
    ))
    entries.append(write_part(
        "demux-4", "1:4 demultiplexer", "Digital logic", ["demux", "demultiplexer", "decoder", "74hc139"],
        "1:4 demultiplexer: routes the input to one of four outputs selected by S0/S1.",
        92, 96, [46, 48],
        [{"id": "in", "label": "I", "name": "input", "x": 4, "y": 18, "kind": "pin", "side": "left"}]
        + [{"id": f"s{i}", "label": f"S{i}", "name": f"select {i}", "x": 4, "y": 50 + i * 12, "kind": "pin", "side": "left"} for i in range(2)]
        + [{"id": f"out{i}", "label": f"Y{i}", "name": f"output {i}", "x": 88, "y": 18 + i * 18, "kind": "pin", "side": "right"} for i in range(4)],
        {"model": "demux", "params": {"select_bits": 2}},
        {"family": "Demultiplexer"},
        {"in": "input", "s0": "input", "s1": "input"} | {f"out{i}": "output" for i in range(4)},
        [], {"shape": "ic", "width": 50, "height": 50, "label": "DEMUX"},
    ))
    entries.append(write_part(
        "decoder-3to8", "3-to-8 binary decoder", "Digital logic", ["decoder", "74138", "binary", "one-hot"],
        "3-to-8 active-high binary decoder.",
        92, 112, [46, 56],
        [{"id": f"a{i}", "label": f"A{i}", "name": f"address {i}", "x": 4, "y": 18 + i * 16, "kind": "pin", "side": "left"} for i in range(3)]
        + [{"id": f"y{i}", "label": f"Y{i}", "name": f"output {i}", "x": 88, "y": 18 + i * 12, "kind": "pin", "side": "right"} for i in range(8)],
        {"model": "decoder", "params": {"bits": 3}},
        {"family": "Decoder"},
        {f"a{i}": "input" for i in range(3)} | {f"y{i}": "output" for i in range(8)},
        [param("bits", "Address bits", 3, 1, 4)],
        {"shape": "ic", "width": 50, "height": 60, "label": "3:8"},
    ))
    entries.append(write_part(
        "encoder-8to3", "8-to-3 priority encoder", "Digital logic", ["encoder", "priority", "74148"],
        "8-to-3 priority encoder. The highest-numbered active input wins; the output is the binary index.",
        92, 112, [46, 56],
        [{"id": f"in{i}", "label": f"I{i}", "name": f"input {i}", "x": 4, "y": 18 + i * 12, "kind": "pin", "side": "left"} for i in range(8)]
        + [{"id": f"out{i}", "label": f"Y{i}", "name": f"output {i}", "x": 88, "y": 40 + i * 16, "kind": "pin", "side": "right"} for i in range(3)],
        {"model": "encoder", "params": {"bits": 3}},
        {"family": "Priority encoder"},
        {f"in{i}": "input" for i in range(8)} | {f"out{i}": "output" for i in range(3)},
        [], {"shape": "ic", "width": 50, "height": 60, "label": "8:3"},
    ))
    entries.append(write_part(
        "full-adder", "Full adder", "Digital logic", ["adder", "full adder", "arithmetic", "7483"],
        "One-bit full adder: sum and carry-out from A, B and carry-in.",
        86, 70, [43, 35],
        [{"id": "a", "label": "A", "name": "A", "x": 4, "y": 18, "kind": "pin", "side": "left"},
         {"id": "b", "label": "B", "name": "B", "x": 4, "y": 35, "kind": "pin", "side": "left"},
         {"id": "cin", "label": "Cin", "name": "carry in", "x": 4, "y": 52, "kind": "pin", "side": "left"},
         {"id": "sum", "label": "S", "name": "sum", "x": 82, "y": 26, "kind": "pin", "side": "right"},
         {"id": "cout", "label": "Cout", "name": "carry out", "x": 82, "y": 48, "kind": "pin", "side": "right"}],
        {"model": "adder", "params": {}},
        {"family": "Arithmetic"},
        {"a": "input", "b": "input", "cin": "input", "sum": "output", "cout": "output"},
        [], {"shape": "adder", "width": 30, "height": 30, "label": "+"},
        body_svg=rect(16, 8, 54, 54) + text(43, 34, "FA", 11) + text(43, 48, "A+B+C", 5),
    ))
    entries.append(write_part(
        "alu-4bit", "4-bit ALU", "Digital logic", ["alu", "arithmetic", "logic unit", "74181"],
        "4-bit arithmetic logic unit. OP=00 add, 01 subtract, 10 AND, 11 OR; carries and zero flag are exposed.",
        128, 116, [64, 58],
        [{"id": f"a{i}", "label": f"A{i}", "name": f"A{i}", "x": 4, "y": 16 + i * 13, "kind": "pin", "side": "left"} for i in range(4)]
        + [{"id": f"b{i}", "label": f"B{i}", "name": f"B{i}", "x": 4, "y": 70 + i * 13, "kind": "pin", "side": "left"} for i in range(4)]
        + [{"id": f"op{i}", "label": f"OP{i}", "name": f"op {i}", "x": 64, "y": 112, "kind": "pin", "side": "bottom"} for i in range(2)]
        + [{"id": f"f{i}", "label": f"F{i}", "name": f"F{i}", "x": 124, "y": 16 + i * 13, "kind": "pin", "side": "right"} for i in range(4)]
        + [{"id": "carry", "label": "C", "name": "carry", "x": 124, "y": 78, "kind": "pin", "side": "right"},
           {"id": "zero", "label": "Z", "name": "zero", "x": 124, "y": 94, "kind": "pin", "side": "right"}],
        {"model": "alu4", "params": {}},
        {"family": "Arithmetic"},
        {f"a{i}": "input" for i in range(4)} | {f"b{i}": "input" for i in range(4)} | {"op0": "input", "op1": "input"} | {f"f{i}": "output" for i in range(4)} | {"carry": "output", "zero": "output"},
        [], {"shape": "ic", "width": 60, "height": 60, "label": "ALU4"},
    ))
    entries.append(write_part(
        "comparator-4bit", "4-bit magnitude comparator", "Digital logic", ["comparator", "magnitude", "7485"],
        "4-bit magnitude comparator: EQ, GT and LT outputs.",
        116, 98, [58, 49],
        [{"id": f"a{i}", "label": f"A{i}", "name": f"A{i}", "x": 4, "y": 16 + i * 13, "kind": "pin", "side": "left"} for i in range(4)]
        + [{"id": f"b{i}", "label": f"B{i}", "name": f"B{i}", "x": 4, "y": 54 + i * 13, "kind": "pin", "side": "left"} for i in range(4)]
        + [{"id": "eq", "label": "=", "name": "equal", "x": 112, "y": 24, "kind": "pin", "side": "right"},
           {"id": "gt", "label": ">", "name": "greater", "x": 112, "y": 48, "kind": "pin", "side": "right"},
           {"id": "lt", "label": "<", "name": "less", "x": 112, "y": 72, "kind": "pin", "side": "right"}],
        {"model": "comparator4", "params": {}},
        {"family": "Arithmetic"},
        {f"a{i}": "input" for i in range(4)} | {f"b{i}": "input" for i in range(4)} | {"eq": "output", "gt": "output", "lt": "output"},
        [], {"shape": "ic", "width": 50, "height": 50, "label": "CMP4"},
    ))
    entries.append(write_part(
        "bcd-7seg", "BCD to 7-segment decoder", "Digital logic", ["bcd", "seven segment", "decoder", "7447"],
        "BCD to seven-segment decoder. Inputs D0..D3; outputs A..G drive a display or LEDs directly.",
        108, 92, [54, 46],
        [{"id": f"d{i}", "label": f"D{i}", "name": f"D{i}", "x": 4, "y": 18 + i * 14, "kind": "pin", "side": "left"} for i in range(4)]
        + [{"id": c, "label": c.upper(), "name": f"segment {c}", "x": 104, "y": 14 + i * 11, "kind": "pin", "side": "right"} for i, c in enumerate("abcdefg")],
        {"model": "bcd7seg", "params": {}},
        {"family": "Decoder"},
        {f"d{i}": "input" for i in range(4)} | {c: "output" for c in "abcdefg"},
        [], {"shape": "ic", "width": 40, "height": 40, "label": "BCD"},
    ))

    # ------------------------------------------------------ sequential
    for part_id, name, ins, outs, kind, params, summary in [
        ("sr-latch", "SR latch (NOR)", [("s", "S"), ("r", "R")], [("q", "Q"), ("qn", "Q̄")], "sr_latch", {}, "NOR SR latch"),
        ("gated-sr", "Gated SR latch", [("s", "S"), ("r", "R"), ("en", "EN")], [("q", "Q"), ("qn", "Q̄")], "gated_sr", {}, "Gated SR latch"),
        ("d-latch", "D latch", [("d", "D"), ("en", "EN")], [("q", "Q"), ("qn", "Q̄")], "d_latch", {}, "Transparent D latch"),
        ("sr-ff", "SR flip-flop", [("s", "S"), ("r", "R"), ("clk", "CLK"), ("en", "EN"), ("reset", "RST"), ("preset", "SET")], [("q", "Q"), ("qn", "Q̄")], "sr_ff", {}, "Edge-triggered SR flip-flop"),
        ("d-ff", "D flip-flop", [("d", "D"), ("clk", "CLK"), ("en", "EN"), ("reset", "RST"), ("preset", "SET")], [("q", "Q"), ("qn", "Q̄")], "d_ff", {}, "Rising-edge D flip-flop"),
        ("jk-ff", "JK flip-flop", [("j", "J"), ("k", "K"), ("clk", "CLK"), ("en", "EN"), ("reset", "RST"), ("preset", "SET")], [("q", "Q"), ("qn", "Q̄")], "jk_ff", {}, "Rising-edge JK flip-flop"),
        ("t-ff", "T flip-flop", [("t", "T"), ("clk", "CLK"), ("en", "EN"), ("reset", "RST"), ("preset", "SET")], [("q", "Q"), ("qn", "Q̄")], "t_ff", {}, "Rising-edge toggle flip-flop"),
    ]:
        n = max(len(ins), len(outs))
        h = max(70, 28 + n * 16)
        left = [{"id": i, "label": l, "name": l, "x": 4, "y": 18 + k * 16, "kind": "pin", "side": "left"} for k, (i, l) in enumerate(ins)]
        right = [{"id": o, "label": l, "name": l, "x": 96, "y": 26 + k * 18, "kind": "pin", "side": "right"} for k, (o, l) in enumerate(outs)]
        body = rect(18, 8, 62, h - 16) + text(49, h / 2, name.split(" ")[0], 8)
        entries.append(write_part(
            part_id, name, "Digital logic", [kind, "flip-flop", "latch", "sequential", "memory"],
            f"{summary}. Q and Q̄ are available; asynchronous reset/preset inputs override the clock where present.",
            100, h, [49, h / 2], left + right,
            {"model": kind, "params": params},
            {"family": "Sequential logic", "trigger": "rising edge" if "ff" in kind else "level"},
            {i: "input" for i, _ in ins} | {o: "output" for o, _ in outs},
            [], {"shape": "flipflop", "width": 40, "height": 40, "label": name.split(" ")[0]},
            body_svg=body,
        ))

    for bits in (4,):
        entries.append(write_part(
            f"counter-{bits}bit", f"{bits}-bit synchronous counter", "Digital logic", ["counter", "binary", "sequential", "74161"],
            f"{bits}-bit synchronous up counter with enable and asynchronous reset. Outputs Q0..Q{bits-1}.",
            128, 84, [64, 42],
            [{"id": "clk", "label": "CLK", "name": "clock", "x": 4, "y": 18, "kind": "pin", "side": "left"},
             {"id": "en", "label": "EN", "name": "enable", "x": 4, "y": 40, "kind": "pin", "side": "left"},
             {"id": "reset", "label": "RST", "name": "reset", "x": 4, "y": 62, "kind": "pin", "side": "left"}]
            + [{"id": f"q{i}", "label": f"Q{i}", "name": f"Q{i}", "x": 124, "y": 16 + i * 14, "kind": "pin", "side": "right"} for i in range(bits)],
            {"model": "counter", "params": {"bits": bits}},
            {"family": "Counter", "modulus": str(2 ** bits)},
            {"clk": "input", "en": "input", "reset": "input"} | {f"q{i}": "output" for i in range(bits)},
            [param("bits", "Bits", bits, 2, 12)],
            {"shape": "ic", "width": 50, "height": 40, "label": f"CNT{bits}"},
        ))
        entries.append(write_part(
            f"ripple-counter-{bits}bit", f"{bits}-bit asynchronous counter", "Digital logic", ["counter", "ripple", "asynchronous", "divider"],
            f"{bits}-bit asynchronous (ripple) counter. Q0 divides the clock by 2, Q1 by 4, and so on.",
            128, 84, [64, 42],
            [{"id": "clk", "label": "CLK", "name": "clock", "x": 4, "y": 18, "kind": "pin", "side": "left"},
             {"id": "en", "label": "EN", "name": "enable", "x": 4, "y": 40, "kind": "pin", "side": "left"},
             {"id": "reset", "label": "RST", "name": "reset", "x": 4, "y": 62, "kind": "pin", "side": "left"}]
            + [{"id": f"q{i}", "label": f"Q{i}", "name": f"Q{i}", "x": 124, "y": 16 + i * 14, "kind": "pin", "side": "right"} for i in range(bits)],
            {"model": "ripple_counter", "params": {"bits": bits}},
            {"family": "Counter", "modulus": str(2 ** bits)},
            {"clk": "input", "en": "input", "reset": "input"} | {f"q{i}": "output" for i in range(bits)},
            [param("bits", "Bits", bits, 2, 12)],
            {"shape": "ic", "width": 50, "height": 40, "label": f"RIP{bits}"},
        ))
        entries.append(write_part(
            f"shift-register-{bits}bit", f"{bits}-bit shift register", "Digital logic", ["shift register", "serial", "parallel", "74164"],
            f"{bits}-bit serial-in/parallel-out shift register. Data shifts toward Q{bits-1} on each rising clock edge.",
            146, 84, [73, 42],
            [{"id": "din", "label": "D", "name": "serial data", "x": 4, "y": 18, "kind": "pin", "side": "left"},
             {"id": "clk", "label": "CLK", "name": "clock", "x": 4, "y": 40, "kind": "pin", "side": "left"},
             {"id": "en", "label": "EN", "name": "enable", "x": 4, "y": 62, "kind": "pin", "side": "left"},
             {"id": "reset", "label": "RST", "name": "reset", "x": 4, "y": 78, "kind": "pin", "side": "left"}]
            + [{"id": f"q{i}", "label": f"Q{i}", "name": f"Q{i}", "x": 142, "y": 12 + i * 9, "kind": "pin", "side": "right"} for i in range(bits)],
            {"model": "shift_register", "params": {"bits": bits}},
            {"family": "Register", "direction": "serial in / parallel out"},
            {"din": "input", "clk": "input", "en": "input", "reset": "input"} | {f"q{i}": "output" for i in range(bits)},
            [param("bits", "Bits", bits, 2, 16)],
            {"shape": "ic", "width": 60, "height": 40, "label": f"SR{bits}"},
        ))

    # ---------------------------------------------------------- display
    entries.append(write_part(
        "seven-segment", "Seven-segment display", "Display", ["display", "seven segment", "led", "digits"],
        "Single-digit seven-segment display. Segments A..G and DP are driven by the connected nets; common cathode.",
        78, 118, [39, 56],
        [{"id": c, "label": c.upper(), "name": f"segment {c}", "x": 8 + i * 9, "y": 114, "kind": "pin", "side": "bottom"} for i, c in enumerate("abcdefg")]
        + [{"id": "dp", "label": "DP", "name": "decimal point", "x": 71, "y": 114, "kind": "pin", "side": "bottom"}]
        + [{"id": "common", "label": "COM", "name": "common cathode", "x": 39, "y": 114, "kind": "pin", "side": "bottom"}],
        {"model": "seven_seg", "params": {"common_anode": False, "common_cathode": True}},
        {"family": "Display", "type": "7-segment"},
        {c: "input" for c in "abcdefg"} | {"dp": "input", "common": "ground"},
        [param("common_anode", "Common anode", False, kind="boolean")],
        {"shape": "display", "width": 30, "height": 50, "label": "7SEG"},
        body_svg=rect(9, 8, 60, 66, fill="#16191d", stroke="#333", r=2)
        + "".join([
            f'<rect x="26" y="16" width="26" height="5" rx="2" fill="#3a1e1e" id="segA"/>',
            f'<rect x="55" y="22" width="5" height="20" rx="2" fill="#3a1e1e" id="segB"/>',
            f'<rect x="55" y="46" width="5" height="20" rx="2" fill="#3a1e1e" id="segC"/>',
            f'<rect x="26" y="64" width="26" height="5" rx="2" fill="#3a1e1e" id="segD"/>',
            f'<rect x="18" y="46" width="5" height="20" rx="2" fill="#3a1e1e" id="segE"/>',
            f'<rect x="18" y="22" width="5" height="20" rx="2" fill="#3a1e1e" id="segF"/>',
            f'<rect x="26" y="42" width="26" height="5" rx="2" fill="#3a1e1e" id="segG"/>',
            f'<circle cx="65" cy="72" r="2.6" fill="#3a1e1e" id="segDP"/>',
        ]),
    ))

    # ---------------------------------------------------------- passives
    entries.append(passive_2pin(
        "inductor-10mh", "Inductor (10 mH)", "Passives", ["inductor", "coil", "henry", "rl", "filter"],
        "10 mH inductor. ngspice transient simulation carries the winding current between segments.",
        {"model": "inductor", "params": {"henries": 0.01}},
        {"family": "Inductor", "inductance": "10 mH"}, length=70, label="10mH",
    ))
    entries.append(passive_2pin(
        "photoresistor", "Photoresistor (LDR)", "Sensors", ["ldr", "light", "photoresistor", "sensor", "analog"],
        "Light-dependent resistor. Drag the illumination slider while the program runs; the resistance changes logarithmically.",
        {"model": "photoresistor", "params": {"r_min": 200.0, "r_max": 200000.0}},
        {"family": "Sensor", "range": "200 ohm .. 200 kohm"}, length=64, label="LDR",
    ))
    entries.append(passive_2pin(
        "thermistor-ntc", "NTC thermistor (10 k)", "Sensors", ["thermistor", "ntc", "temperature", "sensor"],
        "10 k NTC thermistor (B=3950). Temperature is an interactive runtime value.",
        {"model": "thermistor", "params": {"type": "ntc", "r25": 10000.0, "beta": 3950.0, "r_min": 50.0, "r_max": 2000000.0}},
        {"family": "Sensor", "type": "NTC", "B": "3950 K"}, length=64, label="NTC",
    ))
    entries.append(passive_2pin(
        "thermistor-ptc", "PTC thermistor (10 k)", "Sensors", ["thermistor", "ptc", "temperature", "sensor"],
        "10 k PTC thermistor. Temperature is an interactive runtime value.",
        {"model": "thermistor", "params": {"type": "ptc", "r25": 10000.0, "alpha": 3900.0, "r_min": 50.0, "r_max": 2000000.0}},
        {"family": "Sensor", "type": "PTC"}, length=64, label="PTC",
    ))

    # ------------------------------------------------------------ diodes
    def diode_part(part_id, name, sim, props, color="#2b3138", symbol="▶|"):
        w, h = 58, 26
        body = f'<path d="M20 6 L34 13 L20 20 Z" fill="{color}" stroke="#c9ced4" stroke-width="1.2"/>'
        body += f'<line x1="35" y1="6" x2="35" y2="20" stroke="#c9ced4" stroke-width="2"/>'
        body += text(w / 2, 24, symbol, 5)
        return write_part(
            part_id, name, "Diodes", ["diode", part_id, "rectifier", "semiconductor"], name,
            w, h, [w / 2, 13],
            [{"id": "anode", "label": "A", "name": "anode", "x": 4, "y": 13, "kind": "pin", "side": "left"},
             {"id": "cathode", "label": "K", "name": "cathode", "x": w - 4, "y": 13, "kind": "pin", "side": "right"}],
            sim, props,
            {"anode": "passive", "cathode": "passive"}, [],
            {"shape": "diode", "width": 20, "height": 10, "label": "D"},
            body_svg=body,
        )
    entries.append(diode_part("diode-1n4148", "Diode 1N4148",
        {"model": "diode", "params": {"model_name": "D1N4148", "spice_model": ".model D1N4148 D ( IS=2.682n N=1.836 RS=.5664 IKf=.04417 XTI=3 Eg=1.11 CJO=4p M=.3333 VJ=.5 FC=.5 BV=100 IBV=100u TT=20n )"}},
        {"family": "Diode", "vf": "0.7 V", "type": "small signal"}))
    entries.append(diode_part("diode-1n5819", "Schottky diode 1N5819",
        {"model": "diode", "params": {"model_name": "D1N5819", "spice_model": ".model D1N5819 D ( IS=31.7u N=1.05 RS=0.048 BV=40 IBV=1m CJO=120p VJ=0.45 M=0.4 TT=10n )"}},
        {"family": "Diode", "vf": "0.35 V", "type": "Schottky"}, color="#3a4a5a", symbol="▶|S"))
    entries.append(diode_part("diode-zener-5v1", "Zener diode 5.1 V",
        {"model": "diode", "params": {"model_name": "DZ5V1", "spice_model": ".model DZ5V1 D ( IS=1e-14 N=1.5 RS=2 BV=5.1 IBV=0.02 )"}},
        {"family": "Diode", "vf": "5.1 V", "type": "Zener"}, color="#4a3a5a", symbol="▶|Z"))
    entries.append(diode_part("diode-zener-3v6", "Zener diode 3.6 V",
        {"model": "diode", "params": {"model_name": "DZ3V6", "spice_model": ".model DZ3V6 D ( IS=1e-14 N=1.5 RS=2 BV=3.6 IBV=0.02 )"}},
        {"family": "Diode", "vf": "3.6 V", "type": "Zener"}, color="#4a3a5a", symbol="▶|Z"))
    for color_name, code, vf in [("green", "#2ecc71", 2.1), ("blue", "#4a90e2", 3.0), ("yellow", "#f1c40f", 2.0)]:
        entries.append(write_part(
            f"led-5mm-{color_name}", f"LED 5 mm ({color_name})", "Output", ["led", color_name, "light", "indicator"],
            f"Generic {color_name} 5 mm LED, Vf {vf} V, nominal 20 mA.",
            22, 40, [11, 20],
            [{"id": "cathode", "label": "K", "name": "cathode", "x": 7, "y": 35, "kind": "pin", "side": "bottom"},
             {"id": "anode", "label": "A", "name": "anode", "x": 16, "y": 35, "kind": "pin", "side": "bottom"}],
            {"model": "led", "params": {"color": code, "imf": 0.02, "imax": 0.02, "ron": 12.0, "vf": vf}},
            {"family": "LED", "color": color_name, "vf": f"{vf} V"},
            {"anode": "passive", "cathode": "passive"}, [],
            {"shape": "led", "width": 14, "height": 20, "label": "LED"},
            body_svg=f'<path d="M7 12 h10 v8 a5 5 0 0 1 -10 0 z" fill="{code}" opacity="0.55" stroke="#c9ced4" stroke-width="1"/>',
        ))

    # -------------------------------------------------------- transistors
    def transistor_part(part_id, name, model, terminals, spice, props, pnp=False):
        w, h = 70, 74
        body = f'<circle cx="35" cy="30" r="20" fill="#252b31" stroke="#8a949e"/>'
        body += f'<line x1="25" y1="18" x2="25" y2="42" stroke="#c9ced4" stroke-width="2.4"/>'
        body += f'<line x1="25" y1="26" x2="40" y2="18" stroke="#c9ced4" stroke-width="2"/>'
        body += f'<line x1="25" y1="34" x2="40" y2="42" stroke="#c9ced4" stroke-width="2"/>'
        body += f'<path d="M36 20 L30 15 L32 22 Z" fill="#c9ced4"/>'
        body += text(35, 66, "PNP" if pnp else "NPN", 6)
        terms = []
        for tid, label, x in terminals:
            terms.append({"id": tid, "label": label, "name": label, "x": x, "y": h - 6, "kind": "pin", "side": "bottom"})
        return write_part(
            part_id, name, "Transistors", [part_id, "transistor", "switch", "analog", "npn" if not pnp else "pnp"],
            name, w, h, [35, 30], terms,
            {"model": model, "params": {"model_name": part_id.upper().replace("-", ""), "spice_model": spice}},
            props,
            {t[0]: "passive" for t in terminals}, [],
            {"shape": "transistor", "width": 24, "height": 30, "label": "Q"},
            body_svg=body,
        )
    entries.append(transistor_part("transistor-2n3906", "PNP transistor 2N3906", "pnp",
        [("collector", "C", 22), ("base", "B", 35), ("emitter", "E", 48)],
        ".model TRANSISTOR2N3906 PNP ( IS=1.41f BF=180 VAF=18 IKF=0.1 ISE=1e-13 NE=1.5 BR=4 RB=10 RC=1 CJE=9.8p VJE=0.75 MJE=0.33 CJC=8.5p VJC=0.75 MJC=0.33 TF=600p TR=20n )",
        {"family": "Bipolar", "type": "PNP (CBE)"}, pnp=True))
    entries.append(transistor_part("transistor-2n7000", "NMOS transistor 2N7000", "nmos",
        [("source", "S", 22), ("gate", "G", 35), ("drain", "D", 48)],
        ".model TRANSISTOR2N7000 NMOS ( LEVEL=1 VTO=2.1 KP=0.15 LAMBDA=0.01 RD=1 RS=1 )",
        {"family": "MOSFET", "type": "N-channel enhancement"}))
    entries.append(transistor_part("transistor-bs250", "PMOS transistor BS250", "pmos",
        [("source", "S", 22), ("gate", "G", 35), ("drain", "D", 48)],
        ".model TRANSISTORBS250 PMOS ( LEVEL=1 VTO=-2.5 KP=0.12 LAMBDA=0.01 RD=2 RS=2 )",
        {"family": "MOSFET", "type": "P-channel enhancement"}, pnp=True))

    # -------------------------------------------------------- actuators
    entries.append(module_part(
        "servo-sg90", "SG90 servomotor", "Motors and actuators", ["servo", "sg90", "motor", "pwm", "actuator"],
        "Hobby servomotor. A 0.5-2.5 ms pulse at 50 Hz sets the shaft angle; the model reports the decoded pulse, angle and supply state.",
        {"model": "servo", "params": {"min_ms": 0.5, "max_ms": 2.5, "range_deg": 180.0}},
        [("pwm", "PWM"), ("vcc", "VCC"), ("gnd", "GND")],
        properties={"family": "Servo", "torque": "1.8 kg·cm"},
        pin_types={"pwm": "input", "vcc": "power", "gnd": "ground"},
        parameters=[param("min_ms", "Minimum pulse", 0.5, 0.2, 1.5, "ms"), param("max_ms", "Maximum pulse", 2.5, 1.5, 3.0, "ms")],
        width=120, height=120,
    ))
    entries.append(module_part(
        "stepper-28byj48", "28BYJ-48 stepper motor", "Motors and actuators", ["stepper", "28byj", "motor", "unipolar"],
        "Unipolar stepper motor. The four coil nets are monitored; the half-step sequence advances the shaft position.",
        {"model": "stepper", "params": {"step_deg": 0.0879}},
        [("a", "A"), ("b", "B"), ("c", "C"), ("d", "D"), ("vcc", "VCC"), ("gnd", "GND")],
        properties={"family": "Stepper", "steps": "4096/rev"},
        pin_types={"a": "input", "b": "input", "c": "input", "d": "input", "vcc": "power", "gnd": "ground"},
        width=140, height=130,
    ))
    entries.append(module_part(
        "relay-5v", "Relay module (5 V)", "Motors and actuators", ["relay", "switch", "coil", "actuator"],
        "Electromagnetic relay: the coil is a resistor and the contacts are voltage-controlled switches with pickup/dropout hysteresis.",
        {"model": "relay", "params": {"coil_r": 120.0, "pickup": 3.5, "hysteresis": 0.8}},
        [("coil_a", "IN"), ("coil_b", "GND"), ("com", "COM"), ("no", "NO"), ("nc", "NC")],
        properties={"family": "Relay", "coil": "5 V"},
        pin_types={"coil_a": "input", "coil_b": "ground", "com": "passive", "no": "passive", "nc": "passive"},
        parameters=[param("coil_r", "Coil resistance", 120.0, 10.0, 2000.0, "ohm"), param("pickup", "Pickup voltage", 3.5, 0.5, 24.0, "V")],
        width=140, height=120,
    ))
    entries.append(passive_2pin(
        "buzzer-active", "Active buzzer", "Motors and actuators", ["buzzer", "sound", "active", "alarm"],
        "Active buzzer: sounds when its supply voltage is above the threshold. The tone is generated inside the device.",
        {"model": "buzzer", "params": {"type": "active"}},
        {"family": "Buzzer", "type": "active"}, length=54, label="BZ", ids=("pos", "neg"),
    ))
    entries.append(passive_2pin(
        "buzzer-passive", "Passive buzzer", "Motors and actuators", ["buzzer", "sound", "passive", "tone"],
        "Passive buzzer: requires a waveform. Frequency comes from PWM or softToneWrite.",
        {"model": "buzzer", "params": {"type": "passive"}},
        {"family": "Buzzer", "type": "passive"}, length=54, label="BZ~", ids=("pos", "neg"),
    ))

    # ----------------------------------------------------------- sensors
    entries.append(module_part(
        "hc-sr04", "HC-SR04 ultrasonic sensor", "Sensors", ["ultrasonic", "distance", "hc-sr04", "sensor"],
        "Ultrasonic distance sensor. A trigger pulse starts a real echo pulse whose width is 58 us per centimetre of the configured distance.",
        {"model": "hc_sr04", "params": {"max_cm": 400.0}},
        [("vcc", "VCC"), ("trig", "TRIG"), ("echo", "ECHO"), ("gnd", "GND")],
        properties={"family": "Distance sensor", "range": "2-400 cm"},
        pin_types={"vcc": "power", "trig": "input", "echo": "output", "gnd": "ground"},
        parameters=[param("max_cm", "Maximum range", 400.0, 2.0, 400.0, "cm")],
        width=120, height=120, style="sensor",
    ))
    entries.append(module_part(
        "ds18b20", "DS18B20 1-Wire temperature sensor", "Sensors", ["ds18b20", "1-wire", "onewire", "temperature", "sensor", "dallas"],
        "DS18B20 digital temperature sensor on a genuine 1-Wire bus. The ROM address, scratchpad, CRC and conversion timing are modelled; the program must bit-bang the bus through GPIO.",
        {"model": "ds18b20", "params": {"temperature": 25.0, "resolution": 12}},
        [("dq", "DQ"), ("vcc", "VDD"), ("gnd", "GND")],
        properties={"family": "Temperature sensor", "range": "-55 to +125 C"},
        pin_types={"dq": "bidirectional", "vcc": "power", "gnd": "ground"},
        parameters=[
            param("temperature", "Temperature", 25.0, -55.0, 125.0, "C"),
            param("resolution", "Resolution", 12, 9, 12, "bit"),
        ],
        width=110, height=112, style="sensor",
    ))
    entries.append(module_part(
        "mpu6050", "MPU-6050 accelerometer/gyroscope", "Sensors", ["imu", "mpu6050", "i2c", "accel", "gyro"],
        "6-axis MEMS IMU on I2C. WHO_AM_I and the acceleration/gyroscope registers are implemented; orientation is interactive.",
        {"model": "mpu6050", "params": {"address": 104}},
        [("vdd", "VDD"), ("gnd", "GND"), ("scl", "SCL"), ("sda", "SDA")],
        properties={"family": "IMU", "axes": "6"},
        pin_types={"vdd": "power", "gnd": "ground", "scl": "input", "sda": "bidirectional"},
        parameters=[param("address", "I2C address", 104, 0, 127)],
        width=120, height=110, style="sensor",
    ))
    entries.append(module_part(
        "analog-sensor", "Analog sensor (generic)", "Sensors", ["sensor", "analog", "light", "pressure", "load"],
        "Ratiometric analog sensor with an interactive value. The output net is driven between the configured minimum and maximum voltage.",
        {"model": "analog_sensor", "params": {"min_v": 0.0, "max_v": 3.3, "unit": "value"}},
        [("out", "OUT"), ("vcc", "VCC"), ("gnd", "GND")],
        properties={"family": "Analog sensor"},
        pin_types={"out": "analog", "vcc": "power", "gnd": "ground"},
        parameters=[param("min_v", "Minimum output", 0.0, 0.0, 24.0, "V"), param("max_v", "Maximum output", 3.3, 0.0, 24.0, "V")],
        width=110, height=110, style="sensor",
    ))
    entries.append(module_part(
        "rotary-encoder", "Rotary encoder", "Sensors", ["encoder", "rotary", "quadrature", "input"],
        "Incremental quadrature encoder. Rotating it in the UI advances the A/B phase sequence; the program polls both channels.",
        {"model": "rotary_encoder", "params": {}},
        [("a", "A"), ("b", "B"), ("vcc", "VCC"), ("gnd", "GND")],
        properties={"family": "Encoder", "type": "quadrature"},
        pin_types={"a": "output", "b": "output", "vcc": "power", "gnd": "ground"},
        width=120, height=110,
    ))

    # ---------------------------------------------------------- analog ICs
    # ---------------------------------------------------------- analog ICs
    entries.append(dip_part(
        "opamp-lm358", "LM358 dual op-amp (unit A)", "Analog IC", ["opamp", "lm358", "operational amplifier", "analog"],
        "One unit of an LM358-style operational amplifier. Supply rails clip the output.",
        {"model": "opamp", "params": {"gain": 200000.0}},
        left=[("inp", "IN+"), ("inn", "IN−"), ("vcc", "VCC")],
        right=[("out", "OUT"), ("vee", "VEE")],
        properties={"family": "Op-amp", "channels": "2"},
        pin_types={"inp": "input", "inn": "input", "out": "output", "vcc": "power", "vee": "power"},
        parameters=[param("gain", "Open-loop gain", 200000.0, 1000.0, 10000000.0)],
        width=130,
    ))
    entries.append(dip_part(
        "comparator-lm393", "LM393 comparator", "Analog IC", ["comparator", "lm393", "analog"],
        "Analog comparator with a high-gain output stage. The output saturates to the supply rails.",
        {"model": "comparator", "params": {"gain": 1000000.0}},
        left=[("inp", "IN+"), ("inn", "IN−"), ("vcc", "VCC")],
        right=[("out", "OUT"), ("gnd", "GND")],
        properties={"family": "Comparator"},
        pin_types={"inp": "input", "inn": "input", "out": "output", "vcc": "power", "gnd": "ground"},
        width=130,
    ))
    entries.append(dip_part(
        "regulator-7805", "7805 voltage regulator", "Analog IC", ["regulator", "7805", "5v", "power"],
        "Linear 5 V regulator. Output tracks min(vin − dropout, 5 V) with a small output resistance.",
        {"model": "regulator", "params": {"volts": 5.0, "dropout": 1.1, "ron": 0.3, "max_current": 1.0}},
        left=[("vin", "VIN"), ("gnd", "GND")],
        right=[("vout", "VOUT")],
        properties={"family": "Regulator", "output": "5 V"},
        pin_types={"vin": "power", "gnd": "ground", "vout": "power"},
        parameters=[param("volts", "Output voltage", 5.0, 1.2, 24.0, "V")],
        width=120,
    ))
    entries.append(dip_part(
        "regulator-lm317", "LM317 adjustable regulator", "Analog IC", ["regulator", "lm317", "adjustable", "power"],
        "Adjustable linear regulator. The output voltage is a component property (the resistor divider is not required for the behavioural model).",
        {"model": "regulator", "params": {"volts": 3.3, "dropout": 2.5, "ron": 0.3, "max_current": 1.5}},
        left=[("vin", "VIN"), ("gnd", "ADJ")],
        right=[("vout", "VOUT")],
        properties={"family": "Regulator", "output": "adjustable"},
        pin_types={"vin": "power", "gnd": "ground", "vout": "power"},
        parameters=[param("volts", "Output voltage", 3.3, 1.2, 24.0, "V")],
        width=120,
    ))

    # ------------------------------------------------------------ power
    entries.append(write_part(
        "ac-source", "AC source", "Power", ["ac", "sine", "generator", "signal", "source"],
        "Adjustable AC voltage source. Amplitude, frequency and offset are component properties.",
        92, 70, [46, 35],
        [{"id": "pos", "label": "+", "name": "positive", "x": 84, "y": 20, "kind": "pin", "side": "right"},
         {"id": "neg", "label": "−", "name": "negative", "x": 84, "y": 50, "kind": "pin", "side": "right"}],
        {"model": "ac_source", "params": {"amplitude": 2.0, "frequency": 50.0, "offset": 0.0}},
        {"family": "AC source"},
        {"pos": "power", "neg": "passive"},
        [param("amplitude", "Amplitude", 2.0, 0.0, 24.0, "V"), param("frequency", "Frequency", 50.0, 0.01, 100000.0, "Hz"), param("offset", "Offset", 0.0, -24.0, 24.0, "V")],
        {"shape": "source", "width": 30, "height": 30, "label": "~"},
        body_svg=rect(10, 8, 56, 54) + f'<path d="M20 35 q6 -14 12 0 t12 0 t12 0" fill="none" stroke="#7fd18a" stroke-width="2"/>' + text(38, 22, "AC", 7),
    ))
    entries.append(write_part(
        "current-source", "Current source", "Power", ["current", "source", "bias", "analog"],
        "Ideal DC current source. The current is a component property and flows from + to −.",
        80, 66, [40, 33],
        [{"id": "pos", "label": "+", "name": "positive", "x": 74, "y": 20, "kind": "pin", "side": "right"},
         {"id": "neg", "label": "−", "name": "negative", "x": 74, "y": 46, "kind": "pin", "side": "right"}],
        {"model": "current_source", "params": {"amps": 0.001}},
        {"family": "Current source"},
        {"pos": "power", "neg": "passive"},
        [param("amps", "Current", 0.001, 0.0, 2.0, "A")],
        {"shape": "source", "width": 30, "height": 30, "label": "I"},
        body_svg=rect(10, 8, 48, 50) + text(34, 30, "I", 12) + f'<line x1="34" y1="16" x2="34" y2="26" stroke="#c9ced4"/>' + f'<path d="M30 22 L34 28 L38 22" fill="none" stroke="#c9ced4"/>',
    ))

    # --------------------------------------------------------- converters
    # --------------------------------------------------------- converters
    entries.append(dip_part(
        "mcp3008", "MCP3008 10-bit SPI ADC", "Converters", ["adc", "spi", "mcp3008", "10-bit", "analog"],
        "8-channel 10-bit successive-approximation ADC. Channel voltages are sampled from the connected nets; the 3-byte SPI transaction returns the real conversion.",
        {"model": "mcp3008", "params": {"channel": 0}},
        left=[(f"ch{i}", f"CH{i}") for i in range(8)],
        right=[("vdd", "VDD"), ("vref", "VREF"), ("agnd", "AGND"), ("clk", "CLK"), ("miso", "DOUT"), ("mosi", "DIN"), ("cs", "CS"), ("gnd", "DGND")],
        properties={"family": "ADC", "resolution": "10 bit", "channels": "8"},
        pin_types={**{f"ch{i}": "analog" for i in range(8)}, "clk": "input", "cs": "input", "mosi": "input", "miso": "output", "vdd": "power", "vref": "power", "agnd": "ground", "gnd": "ground"},
        parameters=[param("channel", "SPI channel", 0, 0, 1)],
    ))
    entries.append(module_part(
        "adc0832", "ADC0832 8-bit serial ADC", "Converters", ["adc", "adc0832", "spi", "3-wire", "8-bit", "analog"],
        "ADC0832 8-bit successive-approximation ADC on CS/CLK/DIO. CH0 and CH1 are sampled from the connected nets; the 3-wire transaction returns the real 8-bit code.",
        {"model": "adc0832", "params": {}},
        [("cs", "CS"), ("clk", "CLK"), ("dio", "DIO"), ("ch0", "CH0"), ("ch1", "CH1"), ("vcc", "VCC"), ("gnd", "GND")],
        properties={"family": "ADC", "resolution": "8 bit", "channels": "2"},
        pin_types={"cs": "input", "clk": "input", "dio": "bidirectional", "ch0": "analog", "ch1": "analog", "vcc": "power", "gnd": "ground"},
        width=130, height=120, style="sensor",
    ))
    entries.append(module_part(
        "ads1115", "ADS1115 16-bit I2C ADC", "Converters", ["adc", "i2c", "ads1115", "16-bit", "analog"],
        "4-channel 16-bit delta-sigma ADC. The conversion register is computed from the selected input voltage, PGA and the connected nets.",
        {"model": "ads1115", "params": {"address": 72}},
        [("vdd", "VDD"), ("gnd", "GND"), ("scl", "SCL"), ("sda", "SDA"), ("addr", "ADDR"), ("alert", "ALRT"), ("a0", "A0"), ("a1", "A1"), ("a2", "A2"), ("a3", "A3")],
        properties={"family": "ADC", "resolution": "16 bit", "channels": "4"},
        pin_types={"vdd": "power", "gnd": "ground", "scl": "input", "sda": "bidirectional", "a0": "analog", "a1": "analog", "a2": "analog", "a3": "analog"},
        parameters=[param("address", "I2C address", 72, 0, 127)],
        width=130, height=132,
    ))
    entries.append(module_part(
        "pcf8574", "PCF8574 8-bit I2C expander", "Converters", ["gpio expander", "i2c", "pcf8574", "8-bit"],
        "8-bit quasi-bidirectional I2C port expander. A write drives the P0..P7 nets; a read returns the latch value.",
        {"model": "pcf8574", "params": {"address": 39}},
        [("vdd", "VDD"), ("gnd", "GND"), ("scl", "SCL"), ("sda", "SDA"), ("int", "INT")] + [(f"p{i}", f"P{i}") for i in range(8)],
        properties={"family": "GPIO expander", "channels": "8"},
        pin_types={"vdd": "power", "gnd": "ground", "scl": "input", "sda": "bidirectional", **{f"p{i}": "bidirectional" for i in range(8)}},
        parameters=[param("address", "I2C address", 39, 0, 127)],
        width=140, height=126,
    ))
    entries.append(dip_part(
        "mcp23017", "MCP23017 16-bit I2C expander", "Converters", ["gpio expander", "i2c", "mcp23017", "16-bit"],
        "16-bit I2C GPIO expander. IODIR/OLAT/GPIO registers are implemented; output pins drive their nets and input pins read them.",
        {"model": "mcp23017", "params": {"address": 32}},
        left=[(f"io{i}", f"IO{i}") for i in range(8)],
        right=[(f"io{i}", f"IO{i}") for i in range(8, 16)] + [("sda", "SDA"), ("scl", "SCL"), ("vdd", "VDD"), ("gnd", "GND")],
        properties={"family": "GPIO expander", "channels": "16"},
        pin_types={**{f"io{i}": "bidirectional" for i in range(16)}, "sda": "bidirectional", "scl": "input", "vdd": "power", "gnd": "ground"},
        parameters=[param("address", "I2C address", 32, 0, 127)],
        width=170,
    ))
    entries.append(dip_part(
        "shift74hc595", "74HC595 shift register", "Converters", ["shift register", "spi", "595", "serial", "74hc"],
        "8-bit serial-in/parallel-out shift register with output latch. DS/SHCP/STCP are also usable from bit-banged GPIO code.",
        {"model": "shift74hc595", "params": {"channel": 0}},
        left=[(f"q{i}", f"Q{i}") for i in range(8)],
        right=[("ds", "DS"), ("shcp", "SHCP"), ("stcp", "STCP"), ("oe", "OE"), ("mr", "MR"), ("vcc", "VCC"), ("gnd", "GND")],
        properties={"family": "Shift register", "outputs": "8"},
        pin_types={**{f"q{i}": "output" for i in range(8)}, "ds": "input", "shcp": "input", "stcp": "input", "oe": "input", "mr": "input", "vcc": "power", "gnd": "ground"},
        parameters=[param("channel", "SPI channel", 0, 0, 1)],
    ))
    entries.append(module_part(
        "mcp4725", "MCP4725 12-bit I2C DAC", "Converters", ["dac", "i2c", "mcp4725", "12-bit", "analog"],
        "12-bit I2C digital-to-analog converter. The OUT net is driven at the real converted voltage.",
        {"model": "mcp4725", "params": {"address": 96}},
        [("vdd", "VDD"), ("gnd", "GND"), ("scl", "SCL"), ("sda", "SDA"), ("out", "OUT")],
        properties={"family": "DAC", "resolution": "12 bit"},
        pin_types={"vdd": "power", "gnd": "ground", "scl": "input", "sda": "bidirectional", "out": "analog"},
        parameters=[param("address", "I2C address", 96, 0, 127)],
        width=120, height=112,
    ))
    entries.append(module_part(
        "pca9685", "PCA9685 16-channel PWM driver", "Converters", ["pwm", "i2c", "pca9685", "servo", "led driver"],
        "16-channel 12-bit I2C PWM controller. Each PWMx net carries the configured duty cycle.",
        {"model": "pca9685", "params": {"address": 64}},
        [("vdd", "VDD"), ("gnd", "GND"), ("scl", "SCL"), ("sda", "SDA")] + [(f"pwm{i}", f"PWM{i}") for i in range(16)],
        properties={"family": "PWM driver", "channels": "16"},
        pin_types={"vdd": "power", "gnd": "ground", "scl": "input", "sda": "bidirectional", **{f"pwm{i}": "output" for i in range(16)}},
        parameters=[param("address", "I2C address", 64, 0, 127)],
        width=210, height=130,
    ))

    # ----------------------------------------------------------- displays
    entries.append(module_part(
        "tm1638", "TM1638 8-digit display module", "Display", ["tm1638", "display", "seven segment", "buttons"],
        "TM1638 display/key module. The STB/CLK/DIO bit stream is decoded into eight 7-segment digits; the segment pattern is reported.",
        {"model": "tm1638", "params": {}},
        [("vdd", "VDD"), ("gnd", "GND"), ("stb", "STB"), ("clk", "CLK"), ("dio", "DIO")],
        properties={"family": "Display", "digits": "8"},
        pin_types={"vdd": "power", "gnd": "ground", "stb": "input", "clk": "input", "dio": "bidirectional"},
        width=150, height=115, style="display",
    ))
    entries.append(module_part(
        "ssd1306", "SSD1306 128x64 I2C OLED", "Display", ["oled", "ssd1306", "i2c", "display", "128x64"],
        "128x64 monochrome OLED. Command and data streams are decoded into a real framebuffer; the pixel count is reported to the UI.",
        {"model": "ssd1306", "params": {"address": 60}},
        [("vdd", "VDD"), ("gnd", "GND"), ("scl", "SCL"), ("sda", "SDA")],
        properties={"family": "OLED", "resolution": "128x64"},
        pin_types={"vdd": "power", "gnd": "ground", "scl": "input", "sda": "bidirectional"},
        parameters=[param("address", "I2C address", 60, 0, 127), param("height", "Panel height", 64, 32, 64, "px")],
        width=120, height=110, style="display",
    ))
    entries.append(module_part(
        "lcd1602-i2c", "LCD1602 I2C display", "Display", ["lcd", "1602", "i2c", "hd44780", "display"],
        "16x2 character LCD with a PCF8574 I2C backpack. The 4-bit HD44780 command/data protocol is decoded into the visible text.",
        {"model": "lcd1602", "params": {"address": 39}},
        [("vdd", "VDD"), ("gnd", "GND"), ("scl", "SCL"), ("sda", "SDA")],
        properties={"family": "LCD", "format": "16x2"},
        pin_types={"vdd": "power", "gnd": "ground", "scl": "input", "sda": "bidirectional"},
        parameters=[param("address", "I2C address", 39, 0, 127)],
        width=150, height=100, style="display",
    ))

    # ------------------------------------------------------------ serial
    entries.append(module_part(
        "uart-terminal", "Virtual UART terminal", "Communication", ["uart", "serial", "terminal", "console"],
        "Virtual serial peer. Bytes written by serialPuts/serialPrintf appear here; bytes sent from the terminal are returned by serialGetchar.",
        {"model": "uart_terminal", "params": {}},
        [("tx", "TX"), ("rx", "RX"), ("gnd", "GND")],
        properties={"family": "Serial terminal"},
        pin_types={"tx": "output", "rx": "input", "gnd": "ground"},
        width=120, height=100,
    ))

    # ------------------------------------------------------------- power
    entries.append(write_part(
        "ground", "Ground", "Power", ["ground", "gnd", "reference", "0v"],
        "Ground reference. Every ground symbol in a project denotes the same electrical reference node.",
        44, 48, [22, 30],
        [{"id": "gnd", "label": "GND", "name": "ground", "x": 22, "y": 6, "kind": "pin", "side": "top"}],
        {"model": "ground", "params": {}},
        {"family": "Power symbol"},
        {"gnd": "ground"}, [], {"shape": "ground", "width": 20, "height": 20, "label": "GND"},
        body_svg=leg(22, 6, 22, 20) + f'<line x1="10" y1="20" x2="34" y2="20" stroke="#9aa4ad" stroke-width="2"/>'
        + f'<line x1="15" y1="27" x2="29" y2="27" stroke="#9aa4ad" stroke-width="2"/>'
        + f'<line x1="19" y1="34" x2="25" y2="34" stroke="#9aa4ad" stroke-width="2"/>' + text(22, 44, "GND", 5),
    ))
    for volts, slug in [(3.3, "3v3"), (5.0, "5v")]:
        entries.append(write_part(
            f"vcc-{slug}", f"Power rail {volts:g} V", "Power", ["vcc", "power", "rail", slug, "supply"],
            f"Fixed {volts:g} V supply rail. Connect it to the VCC pins of the circuit.",
            44, 48, [22, 18],
            [{"id": "vcc", "label": "VCC", "name": "supply", "x": 22, "y": 42, "kind": "pin", "side": "bottom"}],
            {"model": "vcc", "params": {"volts": volts}},
            {"family": "Power symbol", "voltage": f"{volts:g} V"},
            {"vcc": "power"}, [param("volts", "Voltage", volts, 0.1, 48.0, "V")],
            {"shape": "vcc", "width": 20, "height": 20, "label": f"{volts:g}V"},
            body_svg=leg(22, 34, 22, 42) + f'<line x1="10" y1="34" x2="34" y2="34" stroke="#d9b23a" stroke-width="2"/>'
            + text(22, 18, f"{volts:g}V", 8, fill="#d9b23a"),
        ))
    entries.append(write_part(
        "dc-supply", "Adjustable DC power supply", "Power", ["supply", "psu", "dc", "bench", "adjustable"],
        "Adjustable, current-limited bench supply. The voltage is a component property.",
        90, 74, [45, 37],
        [{"id": "pos", "label": "+", "name": "positive", "x": 82, "y": 22, "kind": "pin", "side": "right"},
         {"id": "neg", "label": "−", "name": "negative", "x": 82, "y": 52, "kind": "pin", "side": "right"}],
        {"model": "dc_supply", "params": {"volts": 5.0, "current_limit": 1.0}},
        {"family": "Bench supply"},
        {"pos": "power", "neg": "ground"},
        [param("volts", "Voltage", 5.0, 0.0, 30.0, "V"), param("current_limit", "Current limit", 1.0, 0.01, 5.0, "A")],
        {"shape": "supply", "width": 40, "height": 32, "label": "+ −"},
        body_svg=rect(10, 8, 52, 58) + text(36, 30, "DC", 11) + text(36, 46, "5.00 V", 6),
    ))

    # ----------------------------------------------------------- write index
    idx_path = LIB / "library.json"
    index = json.loads(idx_path.read_text())
    have = {e["id"] for e in index["components"]}
    for e in entries:
        if e["id"] not in have:
            index["components"].append(e)
            have.add(e["id"])
    idx_path.write_text(json.dumps(index, indent=2) + "\n")
    print(f"generated {len(entries)} components; library has {len(index['components'])}")


if __name__ == "__main__":
    main()
