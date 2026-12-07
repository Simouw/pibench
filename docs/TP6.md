# TP6 integration — 7-segment display and ADC

TP6 is integrated as five ordinary PiBench projects, all seeded by default.
They are not a separate course application: each opens as a normal editable
project, can be saved under a new name and keeps the bundled original intact.

| Step | Project | Purpose |
|---|---|---|
| TP6 pt 1 | `tp6-pt1-seven-segment` | `numberDisplay()` + `shiftOut`, 0..9999 counter |
| TP6 pt 2 | `tp6-pt2-adc-potentiometer` | ADC0832 3-wire ADC + slide potentiometer |
| TP6 pt 3 | `tp6-pt3-photoresistor` | LDR divider on the same ADC path |
| TP6 pt 4 | `tp6-pt4-reactive-runner` | ADC selects one of eight segments |
| TP6 pt 5 | `tp6-pt5-four-digit-runner` | ADC selects a 32-position border segment |

## TP6 pt 1 — segment display

The supplied C sample uses `STB=0`, `CLK=1`, `DIO=2` (WiringPi
numbering: physical 11/12/13).  The TP6 photo uses GPIO24/23/18
(`STB=5`, `CLK=4`, `DIO=1`).  The PiBench project follows the **code sample**
so the provided source structure works unchanged; both wirings are electrically
equivalent.  DIO has a 10 kΩ pull-up in the project.

The segment table follows `P[] = DP GFEDCBA`:

```c
static const uint8_t digits[10] = {
  0x3F, 0x06, 0x5B, 0x4F, 0x66,
  0x6D, 0x7D, 0x07, 0x7F, 0x6F
};
```

`numberDisplay()` uses `shiftOut(DIO, CLK, LSBFIRST, value)` and a single
STB frame with command `0x40`, address `0xC0`, then four digit bytes (most
significant digit first).  The TM1638 display memory puts digits on even
addresses and decimal points on odd addresses, so the frame sends
`d0, dot, d1, dot, d2, dot, d3, dot`.  The main loop counts 0..9999 with a one-second step;
change `STEP_MS` to accelerate it.

## TP6 pt 2 — ADC acquisition

The supplied code and module are an **ADC0832**: 8-bit, 3-wire CS/CLK/DIO,
with CH0/CH1.  The code sample uses:

| ADC0832 | Raspberry Pi (code sample) |
|---|---|
| CS | GPIO17 / physical 11 (`CS=0`) |
| DIO | GPIO18 / physical 12 (`DIO=1`) |
| CLK | GPIO27 / physical 13 (`CLK=2`) |
| CH0 | potentiometer wiper |
| VCC, GND | 3.3 V, GND |

The photo's DATA/CLK/CS wires use GPIO24/23/18 (`5/4/1`); the project follows
the code sample.  `get_ADC_Result()` sends start=1, single=1, channel=0, then
reads 8 MSB-first bits and the 8 LSB-first bits.  It returns `dat1` only when
`dat1 == dat2`, exactly like the supplied source.  The code is completed with
`CS=0` at the start and `CS=1` at the end; the main loop prints the code and
`code * 3.3 / 255` volts.

## TP6 pt 3 — photoresistor

The potentiometer is replaced by an LDR and a 10 kΩ resistor from 3.3 V to
GND, with the midpoint on CH0.  The same `get_ADC_Result()` code runs; use the
photoresistor inspector slider to change illumination.  More light lowers the
LDR resistance and raises the divider voltage.  The code is identical apart
from the printed label; no fake value is injected.

## TP6 pt 4 — reactive runner

Only one digit and one segment are lit.  The ADC0832 returns an 8-bit code
(0..255); `segment = code * 8 / 256` selects:

```
a, b, c, d, e, f, g, dp
```

The potentiometer is wired with `a` at 3.3 V and `b` at GND, so moving the
inspector slider to 1.0 puts the wiper at GND (code 0, segment `a`) and 0.0
puts it at 3.3 V (code 255, segment `dp`).

For pt 4 the ADC must coexist with the TM1638, so the project moves the ADC
pins to `CS=3`, `DIO=0`, `CLK=2` (physical 15/11/13) and keeps the TM1638 at
`STB=5`, `CLK=4`, `DIO=1` (physical 18/16/12).  The ADC protocol is unchanged.
The display frame uses `0x40`, `0xC0`, eight bytes (four digits + four dot
bytes); the selected digit's even-address byte contains `1 << segment`, the
others zero.  No frontend state is injected; the
segment comes from the C program's ADC reading.

## TP6 pt 5 — four-digit border

The position is extended to 32 border positions:

```
position = code * 32 / 256
digit    = position / 8
segment  = position % 8
```

The original PDF's reactive-runner sequence figure is not present in the
supplied file, so PiBench documents this consistent traversal rather than
claiming to reproduce an unavailable image.  The C program still lights exactly
one segment at a time and drives the real TM1638 protocol.

## Acceptance

* `cargo test -p pibench-server --test examples` compiles every TP6 project.
* The full example smoke suite starts every TP6 project.
* `tests/protocol.rs` validates the TM1638 display and key protocol.
* `tests/examples_run.rs` checks the ADC0832 against the real pot, LDR and
  reactive-runner projects.
* `tests/examples_run.rs` starts the whole library and the key integrated
  examples.
* The browser suite opens the Examples browser and confirms the TP6 projects are
  present in the default library.

## Deliberate omissions

* No course dashboard, quiz or guided workflow; these are ordinary projects.
* No copy of the private PDF is committed; this page summarises the observable
  requirements only.
* The unavailable original sequence graphic is not invented; the chosen
  traversal is explicit in `tp6-pt5-four-digit-runner/main.c`.
