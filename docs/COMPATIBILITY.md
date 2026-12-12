# Laboratory compatibility matrix

The supplied ITI3 laboratory documents were found locally under
`/home/cmo/iti/elec/TDTP/` and read: sessions 1–3, sessions 5/6, tutorials 1–5,
`TP6.pdf` and `TP_I2C.pdf`.  Physical setup, Raspberry Pi configuration, SSH,
Wi-Fi and deployment exercises are excluded by design.

Status values: **full** = circuit and program behaviour validated by automated
tests; **partial** = usable with documented omissions; **missing** = not
implemented.

| Assignment / exercise | Required components | Required capability | WiringPi / protocol | Status | Evidence / gap |
|---|---|---|---|---|---|
| S1: LED + resistor, V/I/P measurement | LED, resistor, DC supply | DC circuit, DMM | none | **full** | `solver::led_through_resistor_lights`, DMM test |
| S1: series/parallel resistors, divider | resistors, supply | nodal solve, DMM resistance | none | **full** | DMM voltage/current/resistance test |
| S1: power and battery life | battery, load, switch | current/power, battery model | none | **partial** | current/power measured; energy/autonomy is not integrated |
| S1: RC charge/discharge | R, C, supply, scope | transient, scope | none | **full** | RC analytic test (0.15 %), scope traces |
| S2: half-wave rectifier | diode, R, AC source | diode + AC transient | none | **full** | rectifier test |
| S2: Zener regulation | Zener, R, supply | Zener model | none | **full** | Zener kernel; analog suite |
| S2: NPN bias / output curves | 2N2222/2N3904, resistors, two supplies | NPN model, sweep by hand | none | **partial** | DC operating point works; no automated sweep UI |
| S2: astable multivibrator | 2 NPN, 2 C, 4 R, LEDs | mixed transient, feedback | none | **partial** | components and ngspice exist; no dedicated acceptance test |
| S3: blink an LED on GPIO19 | Pi, LED, resistor | GPIO output | `wiringPiSetup`, `pinMode`, `digitalWrite`, `delay` | **full** | `e2e::blink_led_and_read_button_end_to_end` |
| S3: read a push button | Pi, button | GPIO input, pull | `digitalRead`, `pullUpDnControl` | **full** | same test + solver pull tests |
| S3: 3-LED bar | Pi, 3 LEDs | multiple outputs | GPIO | **full** | multi-output solver; examples |
| S3: event counter + active buzzer | Pi, button, LEDs, active buzzer | interrupts, buzzer | `wiringPiISR`, `digitalWrite` | **full** | ISR test, buzzer test, timing test |
| T1: DC bias point | resistors, sources, transistor | nodal/analog | none | **full** | divider/transistor models |
| T2: NAND equivalents | gates | logic kernels | none | **full** | gate truth tables; users can build them |
| T3: half/full adder | gates or adder | combinational | none | **full** | `full_adder_matches_truth_table` |
| T4: counters/FSM with D FF | D FF, gates, clock | sequential | none | **full** | D FF, counter, shift, ALU tests |
| T4: sequence 0-1-3-5-7 | D FF + gates | sequential feedback | none | **partial** | kernels support it; no dedicated automated circuit |
| T5: ALU / arithmetic | gates, adder, ALU | combinational | none | **full** | ALU and adder tests |
| TP6: TM1638 4-digit display | TM1638, Pi | bit-banged 3-wire | `digitalWrite`, `shiftOut` | **full** | display writes and 0x42 key scan validated with real C |
| TP6: MCP3008 ADC + pot | MCP3008, pot, Pi | SPI + analog | `wiringPiSPISetup`, `wiringPiSPIDataRW` | **full** | ADC conversion and real-C test |
| TP6: photoresistor ADC | LDR, MCP3008 | interactive sensor | SPI | **full** | LDR divider test; ADC samples net |
| TP6: reactive runner (7-seg) | TM1638, pot | display + ADC | SPI/bit-bang | **partial** | display/key scan and ADC work; exact worksheet demo not automated |
| TP_I2C: LCD1602 via PCF8574 | PCF8574, LCD1602, Pi | I2C, HD44780 4-bit | `wiringPiI2C*` | **full** | LCD nibble decode test |
| TP_I2C: DS18B20 thermometer | DS18B20 | 1-Wire | GPIO bit-bang (open drain) | **full** | reset/presence, ROM search, MATCH/SKIP, scratchpad, CRC and resolution validated with real C |
| TP_I2C: HC-SR04 distance | HC-SR04, Pi | trigger/echo timing | `digitalWrite`, `digitalRead`, `delayMicroseconds` | **full** | echo width test |
| TP_I2C: threaded temperature+distance | sensors, Pi | pthreads, ISR | pthread + `wiringPiISR` | **full** | multithreaded GPIO, ISR, DS18B20 and HC-SR04 are independently tested |
| TP_I2C: LCD + hold button | LCD, button | I2C + ISR | `wiringPiI2C*`, `wiringPiISR` | **full** | components and ISR tests |
| Mini-project: reusable runner circuit | arbitrary | composition | none | **partial** | reusable blocks work; no guided project |
| S5/6: I2C/SPI protocol questions | logic analyzer | decoding | none | **full** | SPI/I2C/UART decoders in the analyzer |

## Notes

* The lab documents use Raspberry Pi 4B, which is the default board.
* `wiringPiDev` LCD helpers (`lcdInit`, `lcdPuts`, ...) are **not** provided by
  the virtual library; the I2C backpack path uses `wiringPiI2C*`, which is what
  the TP_I2C I2C section describes.  The parallel HD44780 path is not
  implemented.
* The TM1638 model decodes display writes and the datasheet 0x42 key-scan
  sequence, including bidirectional DIO, so button exercises are supported.
  DIO is open drain and needs a pull-up (many modules provide one).
* No automated test currently reproduces the exact astable multivibrator or the
  0-1-3-5-7 sequence; the required kernels exist and are independently tested.
  These remain validation work, not claimed results.
* Energy/autonomy questions require integration over time; instantaneous
  power/current are measured, but an energy meter is not exposed.
* PiBench exposes a virtual Linux `/sys/bus/w1/devices` tree inside the
  sandbox.  It is generated from simulated sensor state, bind-mounted
  read-only, and never touches the host `/sys` or a kernel driver.  Both the
  w1-filesystem path and GPIO bit-banging are supported and share the same
  DS18B20 model.

## 2D robotics sandbox

A generic 2D robotics sandbox is available as an opt-in project field.  It
simulates a differential-drive chassis, configurable motors/wheels/sensors, a
user-drawn physical world and the L298N/TCRT5000/TCS3472/ST7066 hardware.  It
does not implement a mission, planner, route, assignment file format or
assignment-specific scoring; those remain the student's work.
