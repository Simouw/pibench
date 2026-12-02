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


def passive_2pin(part_id, name, category, keywords, description, sim, props, length=64, label=""):
    w, h = length, 26
    body = rect(14, 8, w - 28, 10, fill="#6b4b3a")
    body += text(w / 2, 22, label, 6, fill="#d9c8bf")
    terms = [
        {"id": "a", "label": "1", "name": "pin 1", "x": 4, "y": 13, "kind": "pin", "side": "left"},
        {"id": "b", "label": "2", "name": "pin 2", "x": w - 4, "y": 13, "kind": "pin", "side": "right"},
    ]
    return write_part(
        part_id, name, category, keywords, description, w, h, [w / 2, 13], terms, sim, props,
        {"a": "passive", "b": "passive"}, [], {"shape": "two_pin", "width": 30, "height": 12, "label": label},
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
        "ssd1306", "SSD1306 128x64 I2C OLED", "Display", ["oled", "ssd1306", "i2c", "display", "128x64"],
        "128x64 monochrome OLED. Command and data streams are decoded into a real framebuffer; the pixel count is reported to the UI.",
        {"model": "ssd1306", "params": {"address": 60}},
        [("vdd", "VDD"), ("gnd", "GND"), ("scl", "SCL"), ("sda", "SDA")],
        properties={"family": "OLED", "resolution": "128x64"},
        pin_types={"vdd": "power", "gnd": "ground", "scl": "input", "sda": "bidirectional"},
        parameters=[param("address", "I2C address", 60, 0, 127)],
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
