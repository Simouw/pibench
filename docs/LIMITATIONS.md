# Known limitations

PiBench is explicit about what is not modelled.  Unsupported behaviour produces
a diagnostic; it is never silently replaced with a successful result.

## Simulation

* **Digital logic is quasi-static.**  Gates have zero propagation delay;
  sequential devices are edge triggered.  There is no gate-level timing,
  setup/hold analysis or wire delay.
* **Analog uses segmented transients.**  The ngspice worker runs 1–20 ms
  segments and carries capacitor voltage / inductor current between them.  It
  is not a continuous transient solver; internal semiconductor charge state is
  re-established each segment.
* **PWM is a duty-cycle model.**  The electrical solver reports average
  voltages; it does not synthesise a 20 kHz waveform per edge.  A polling
  `digitalRead` of a PWM pin sees the average.
* **Servo decoding assumes the configured PWM frequency.**  SoftPWM is 100 Hz;
  hardware PWM frequency comes from range/clock.  A servo needs a 50 Hz frame.
* **Stepper model** tracks the documented half-step phase sequence; it does not
  model torque, pull-in/pull-out or mechanical resonance.
* **Relay model** uses a voltage-controlled switch with pickup/dropout
  hysteresis; contact bounce and coil inductance are not modelled.
* **Motor model** is voltage-based with a deadband.  There is no inertia,
  back-EMF, winding inductance, friction, load or thermal model.
* **Battery** is a voltage source with series resistance; no discharge curve.
* **Wires and breadboard contacts are ideal.**
* **One Raspberry Pi per project**; the 40-pin header is simulated; BCM 28–31
  (P5-only) are unavailable.
* **No schematic view.**  The breadboard canvas is the editor; the same netlist
  could drive a schematic renderer in a future release.

## Components

* DHT11/DHT22, DS18B20 1-Wire, HX711/load cells, WS2812B, LED matrices, TM1637,
  parallel HD44780, matrix-keypad scanning and multi-gate 74HC packages are not
  implemented and are not advertised as functional.
* The SSD1306 stores a real framebuffer but the current UI reports its pixel
  count/state rather than rendering the bitmap.
* The PCF8574 read path returns the output latch; it does not model a pin being
  externally forced low.
* The MCP23017 interrupt registers are not implemented (GPIO/IODIR/OLAT/GPPU
  are).
* The LM358/LM393 behavioural models clip to the supply rails with ideal
  diodes; they do not model slew rate, input bias current or output stage
  saturation voltage precisely.
* The 555 timer model is not shipped: its catalogue entry exists, but no
  manifest is advertised until the behavioural kernel is validated.
* Imported Fritzing parts remain visual-only until a simulation model is added.

## Protocols

* I2C/SPI transactions are delivered as bus events when the wiringPi API is
  called.  Bus pins are checked for wiring, but bit-level bus arbitration,
  clock stretching, multi-master and electrical bus capacitance are not
  modelled.
* UART is a virtual peer (terminal), not a physical UART line model.  Framing
  errors and baud-rate mismatch between two external devices are not simulated.
* There is no 1-Wire implementation.

## Instruments

* The DMM supports DC voltage, AC RMS from the recent analog trace, branch
  current, resistance, continuity, an approximate diode test and power.
  It does not model probe burden voltage, input impedance or autoranging.
* Resistance/continuity use a dedicated unpowered measurement solve; a real
  ohmmeter in a powered circuit can be damaged, while PiBench zeroes sources
  for the measurement.
* Energy integration and battery autonomy are not provided as measured values.
* The oscilloscope has cursors, min/max/peak-to-peak/RMS/frequency/duty, CSV,
  single acquisition and edge trigger.  It is not a sampling oscilloscope and
  cannot show a PWM carrier above the engine's step rate.
* Logic analyser decoding covers SPI mode 0, I2C and UART 8N1 from the recorded
  edge stream; other decoders are not integrated.
* There is no circuit image export or waveform archive beyond CSV.

## Reusable blocks

* Blocks are electrically real: instances are expanded into the same netlist,
  including nested blocks.
* Editing is done by detaching a block instance, editing the resulting
  components, and encapsulating them again.  A dedicated block-editor canvas is
  future work.
* Interactions with components *inside* a block while it is instantiated are not
  exposed; detach to interact with internal pots/buttons.

## Runtime and platform

* Arch Linux is the tested platform.  Other Linux systems with the same
  libraries should work.
* The sandbox requires bubblewrap and unprivileged user namespaces.  Without
  them PiBench falls back to rlimits and reports `sandbox: false`; this is not
  suitable for untrusted code.
* Compiler and program limits: 2 GiB address space, 256 file descriptors,
  64 MiB output files, 120 s compile timeout.
* Programs run in real time.
* No Python (gpiozero/RPi.GPIO/pigpio/libgpiod), clangd or GDB integration.
* No physical GPIO, SSH, SFTP, remote deployment, Arduino/ESP32/STM32 or
  robotics environment.  The deferred 2D/3D environment is not implemented.

## Packaging

* The Tauri bundle needs the resource layout in INSTALL.md; the supported
  deployment is `scripts/install.sh` / release bundles.
* Imported parts are session-local until written into the component library.
