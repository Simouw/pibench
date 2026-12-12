# Built-in example library

TP6 is mapped to five dedicated projects; see [TP6.md](TP6.md).

Every project below is a normal PiBench project: open it, press Run, observe,
then edit freely.  The bundled originals are seeded once into the user project
store; saving under a new name never overwrites the reference copy.

Run `cargo test -p pibench-server --test examples` to compile every project and
`cargo test -p pibench-server --test examples_run` to start every project and
exercise the key scenarios.

## GPIO — TP3

| Ref | Scenario | Project | Status | Notes |
|---|---|---|---|---|
| TP3-A | LED blink | `01-led-blink` | already validated | GPIO17, 220 Ω |
| TP3-B | Read a push button | `16-button-read` | new | pull-up, terminal output |
| TP3-C | Button-controlled LED | `02-button-controlled-led` | already validated | press starts/stops |
| TP3-D | LED event counter + buzzer | `17-led-counter-buzzer` | new | 0/1/2/3, active buzzer, reset |

## PWM and motors — TP4

| Ref | Scenario | Project | Status | Notes |
|---|---|---|---|---|
| TP4-A | PWM brightness | `03-pwm-led` | already validated | GPIO18 hardware PWM |
| TP4-B | Breathing | `18-pwm-breathing` | new | 0..100..0 duty |
| TP4-C | PWM active buzzer | `19-pwm-buzzer` | new | 50% vs 20% duty |
| TP4-D | Dual motor direction | `04-dual-motor` | already validated | L293D, forward/reverse/turn |
| TP4-E | Motor speed | `20-motor-speed` | new | editable `SPEED_PERCENT` |
| TP4-F | Motor ramp | `21-motor-ramp` | new | 0..100..0 soft PWM |

The assignment text inconsistently names L298N/L293D/L289N.  PiBench ships the
modelled **L293D**; the wiring and enable/input programming differences from an
L298N are documented in the project description and `docs/COMPONENTS.md`.

## 1-Wire — TP5

| Ref | Scenario | Project | Status | Notes |
|---|---|---|---|---|
| TP5-A | DS18B20 via Linux w1 | `22-ds18b20-w1` | new | `/sys/bus/w1/devices/.../w1_slave`, BCM4 |
| extra | Bit-banged DS18B20 | `09-ds18b20-temperature` | already validated | ROM/scratchpad/CRC |
| extra | Multiple sensors | `10-multiple-onewire` | already validated | SEARCH/MATCH ROM |

The virtual w1 tree is generated from the simulated DS18B20 state and is
bind-mounted read-only inside the sandbox.  The host `/sys` is never touched.

## I2C — LCD, sensors and multithreading

| Ref | Scenario | Project | Status | Notes |
|---|---|---|---|---|
| I2C-A | LCD1602 | `23-lcd1602` | new | PCF8574 backpack at 0x27 |
| I2C-B | LCD thermometer | `24-lcd-thermometer` | new | w1fs + LCD |
| I2C-C | LCD distance | `25-lcd-distance` | new | HC-SR04 + LCD |
| I2C-D | Multithreaded monitor | `15-multithreaded-hold` | new | pthreads, LCD |
| I2C-E | HOLD / resume | `15-multithreaded-hold` | new | GPIO ISR toggles HOLD |

`15-multithreaded-hold` is the integrated release acceptance project: two
sensor threads, mutex-protected shared values, an LCD writer, a real GPIO
interrupt, repeated HOLD/resume, runtime temperature/distance changes and clean
thread joins.

## Displays and ADC — TP6

| Ref | Scenario | Project | Status | Notes |
|---|---|---|---|---|
| TP6 pt 1 | TM1638 number display and counter | `tp6-pt1-seven-segment` | new | `numberDisplay()`, `shiftOut`, 0..9999 |
| TP6 pt 2 | ADC potentiometer | `tp6-pt2-adc-potentiometer` | new | ADC0832 3-wire `get_ADC_Result()` |
| TP6 pt 3 | ADC photoresistor | `tp6-pt3-photoresistor` | adapted | LDR divider on the ADC0832 |
| TP6 pt 4 | Reactive runner | `tp6-pt4-reactive-runner` | adapted | ADC code selects one of eight segments |
| TP6 pt 5 | Four-digit border | `tp6-pt5-four-digit-runner` | new | 32-position documented traversal across four digits |

The supplied TP6 code and module are an ADC0832 (8-bit, 3-wire CS/CLK/DIO).
The project uses the code sample's pins (CS=0, DIO=1, CLK=2); the photo's
GPIO24/23/18 wiring is documented as an equivalent.  The reactive-runner
sequence figure is absent from the supplied PDF, so the traversal is documented
in the project source rather than claimed to be the unpublished original.

## Other examples

| Project | Area |
|---|---|
| `05-breadboard-led` | breadboard row buses |
| `06-rc-charge` | ngspice RC transient + scope |
| `08-full-adder` | digital full adder |
| `11-ssd1306-graphics` | OLED framebuffer animation |
| `12-tm1638-buttons` | display + key scan + LEDs |
| `13-schematic-rc-filter` | schematic view + live voltages |
| `14-hierarchical-blocks` | nested divide-by-4 blocks |
| `26-robot-sandbox` | generic L298N + TCRT5000 + TCS3472 + ST7066 sandbox with paths and coloured objects |

## Compilation and flags

All examples compile with the normal PiBench flags (`-std=gnu11`, `-O2 -g
-Wall -Wextra`, `-I/wiringpi/include`).  Threaded examples link with `-pthread`.
No PiBench-specific source API is used; the only additional runtime interface is
the virtual Linux w1 tree, which is a standard filesystem path.

## Known gaps

- The supplied TP6 C samples were used for the segment/ADC code; the TP6 pt 4/5
  border sequence is a documented consistent traversal, not a claim of the
  original unpublished sequence.
- The L298N model is standard-module behaviour; check it against the actual
  module on a bench.  The robotics example is a component demonstration, not a
  line follower or a course solution.
