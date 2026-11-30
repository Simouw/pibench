#!/usr/bin/env python3
"""Generate the example project files from the standalone .c sources.

The .c files are the deliverable that students copy to a physical Raspberry Pi;
the project.json files are the same programs packaged with a circuit so they can
be opened directly in PiBench.  Keeping the generator in the repository makes the
relationship auditable.
"""
import json
import pathlib

ROOT = pathlib.Path(__file__).resolve().parent.parent
EX = ROOT / "examples"


def inst(cid, part, x, y, props=None, label=None, rotation=0):
    return {
        "id": cid,
        "part": part,
        "x": x,
        "y": y,
        "rotation": rotation,
        "label": label or cid,
        "props": props or {},
    }


def wire(wid, a, b, color="#3fb950"):
    return {
        "id": wid,
        "a": {"component": a[0], "terminal": a[1]},
        "b": {"component": b[0], "terminal": b[1]},
        "color": color,
        "points": [],
    }


def project(name, description, comps, wires, code_file, zoom, pan, tick=1):
    code = (EX / code_file).read_text()
    return {
        "format": "pibench-project",
        "version": 1,
        "meta": {
            "name": name,
            "description": description,
            "created": "2026-11-30T00:00:00Z",
            "modified": "2026-11-30T00:00:00Z",
        },
        "board": {"model": "rpi4b"},
        "components": comps,
        "wires": wires,
        "source": {"files": {"main.c": code}, "active": "main.c"},
        "sim": {"vdd": 3.3, "tick_ms": tick, "settle_iterations": 3},
        "ui": {"zoom": zoom, "pan": pan, "sidebar_collapsed": False},
    }


def write(folder, proj):
    d = EX / folder
    (d / "project.json").write_text(json.dumps(proj, indent=2) + "\n")
    print("wrote", d / "project.json")


PI = lambda: inst("Pi", "rpi4b", 30, 30, label="Pi")

write(
    "01-led-blink",
    project(
        "LED blink",
        "Blink an LED on GPIO 17 through a 220 ohm resistor.",
        [
            PI(),
            inst("R1", "resistor", 400, 92, {"ohms": 220}),
            inst("LED1", "led-5mm-red", 468, 78, label="LED1"),
        ],
        [
            wire("w1", ("Pi", "phys11"), ("R1", "a"), "#e5534b"),
            wire("w2", ("R1", "b"), ("LED1", "anode"), "#e5534b"),
            wire("w3", ("LED1", "cathode"), ("Pi", "phys6"), "#4b5563"),
        ],
        "01-led-blink/main.c",
        1.6,
        [24, 20],
    ),
)

write(
    "02-button-controlled-led",
    project(
        "Button controls LED",
        "Read a push button on GPIO 27 with the internal pull-up and mirror it on the LED.",
        [
            PI(),
            inst("R1", "resistor", 400, 80, {"ohms": 220}),
            inst("LED1", "led-5mm-red", 468, 66),
            inst("SW1", "pushbutton", 396, 190),
        ],
        [
            wire("w1", ("Pi", "phys11"), ("R1", "a"), "#e5534b"),
            wire("w2", ("R1", "b"), ("LED1", "anode"), "#e5534b"),
            wire("w3", ("LED1", "cathode"), ("Pi", "phys6"), "#4b5563"),
            wire("w4", ("Pi", "phys13"), ("SW1", "a"), "#3fb950"),
            wire("w5", ("SW1", "b"), ("Pi", "phys6"), "#4b5563"),
        ],
        "02-button-controlled-led/main.c",
        1.6,
        [24, 20],
    ),
)

write(
    "03-pwm-led",
    project(
        "PWM LED dimmer",
        "Hardware PWM on GPIO 18 (PWM0) sweeps an LED from 0 to 100% brightness.",
        [
            PI(),
            inst("R1", "resistor", 400, 92, {"ohms": 220}),
            inst("LED1", "led-5mm-red", 468, 78),
        ],
        [
            wire("w1", ("Pi", "phys12"), ("R1", "a"), "#f2b544"),
            wire("w2", ("R1", "b"), ("LED1", "anode"), "#e5534b"),
            wire("w3", ("LED1", "cathode"), ("Pi", "phys6"), "#4b5563"),
        ],
        "03-pwm-led/main.c",
        1.6,
        [24, 20],
    ),
)

write(
    "04-dual-motor",
    project(
        "Dual motor control (L293D)",
        "Two DC motors behind an L293D: direction reversal on both channels and PWM speed control on motor 2.",
        [
            inst("Pi", "rpi4b", 20, 20, label="Pi"),
            inst("U1", "l293d", 390, 40),
            inst("M1", "dc-motor", 500, 26),
            inst("M2", "dc-motor", 500, 120),
            inst("BT1", "battery-4xaaa", 380, 230),
        ],
        [
            wire("w1", ("Pi", "phys2"), ("U1", "vcc"), "#e5534b"),
            wire("w2", ("Pi", "phys6"), ("U1", "gnd"), "#4b5563"),
            wire("w3", ("BT1", "pos"), ("U1", "vm"), "#e5534b"),
            wire("w4", ("BT1", "neg"), ("U1", "gnd"), "#4b5563"),
            wire("w5", ("U1", "en1"), ("Pi", "phys4"), "#e5534b"),
            wire("w6", ("U1", "in1"), ("Pi", "phys11"), "#3fb950"),
            wire("w7", ("U1", "in2"), ("Pi", "phys13"), "#3fb950"),
            wire("w8", ("U1", "out1"), ("M1", "pos"), "#f2b544"),
            wire("w9", ("U1", "out2"), ("M1", "neg"), "#f2b544"),
            wire("w10", ("U1", "en2"), ("Pi", "phys15"), "#3fb950"),
            wire("w11", ("U1", "in3"), ("Pi", "phys16"), "#3fb950"),
            wire("w12", ("U1", "in4"), ("Pi", "phys18"), "#3fb950"),
            wire("w13", ("U1", "out3"), ("M2", "pos"), "#b79cff"),
            wire("w14", ("U1", "out4"), ("M2", "neg"), "#b79cff"),
        ],
        "04-dual-motor/main.c",
        1.12,
        [20, 12],
    ),
)

write(
    "06-rc-charge",
    project(
        "RC charge and discharge",
        "A 1 kOhm / 10 uF RC network driven by GPIO 17. The capacitor voltage is solved by ngspice; the Scope tab shows the analog traces.",
        [
            PI(),
            inst("R1", "resistor", 400, 92, {"ohms": 1000}),
            inst("C1", "capacitor-ceramic-100nf", 500, 86, {"farads": 10e-6}),
        ],
        [
            wire("w1", ("Pi", "phys11"), ("R1", "a"), "#e5534b"),
            wire("w2", ("R1", "b"), ("C1", "a"), "#57c4ff"),
            wire("w3", ("C1", "b"), ("Pi", "phys6"), "#4b5563"),
        ],
        "06-rc-charge/main.c",
        1.7,
        [24, 20],
    ),
)

write(
    "05-breadboard-led",
    project(
        "Breadboard LED",
        "The same blink circuit built on a real breadboard part: GPIO 17 to row 30, resistor and LED across rows, row 1 back to GND.",
        [
            PI(),
            inst("BB1", "breadboard-full", 30, 270),
            inst("R1", "resistor", 560, 330, {"ohms": 220}),
            inst("LED1", "led-5mm-red", 630, 318),
        ],
        [
            wire("w1", ("Pi", "phys11"), ("BB1", "A30"), "#e5534b"),
            wire("w2", ("BB1", "C30"), ("R1", "a"), "#e5534b"),
            wire("w3", ("R1", "b"), ("LED1", "anode"), "#e5534b"),
            wire("w4", ("LED1", "cathode"), ("BB1", "A1"), "#4b5563"),
            wire("w5", ("BB1", "D1"), ("Pi", "phys6"), "#4b5563"),
        ],
        "05-breadboard-led/main.c",
        1.25,
        [20, 10],
    ),
)
