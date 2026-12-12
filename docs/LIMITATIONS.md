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
* **1-Wire is timing-based and real-time.**  The model accepts reset low times
  >=400 us and classifies slots by the locally measured low duration; a heavily
  loaded host can still produce timing diagnostics.  Parasite power is not
  modelled (external VDD is required), and the Linux `w1` sysfs interface is
  not emulated.
* **Schematic layout is visual only.**  It is keyed by stable instance/wire ids
  and never changes connectivity, but there is no electrical rule check
  specific to schematic geometry (ERC), no auto-placement optimiser and no
  multi-sheet hierarchy beyond reusable blocks.

## Components

* DHT11/DHT22, HX711/load cells, WS2812B, LED matrices, TM1637, parallel
  HD44780, matrix-keypad scanning and multi-gate 74HC packages are not
  implemented and are not advertised as functional.
* The DS18B20 supports externally powered operation.  Parasite power is not
  modelled; a sensor with VDD disconnected does not answer a reset.
* The SSD1306 renders the actual framebuffer.  Contrast is reported but not used
  to change the drawn brightness, and the charge-pump/timing registers are
  accepted without a timing model.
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
* 1-Wire is implemented at the DS18B20 level (ROM commands, scratchpad,
  conversion, CRC, search) and through a generated virtual Linux
  `/sys/bus/w1/devices` tree.  Other 1-Wire families and the real host `w1`
  kernel interface are not modelled.
* The virtual w1 tree represents the kernel's completed conversion results; it
  does not reproduce kernel-driver scheduling or the full sysfs attribute
  surface (only the files listed in WIRINGPI.md are generated).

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
* Circuit images export as PNG/SVG; waveform archive is CSV only.

## Reusable blocks

* Blocks are electrically real: instances are expanded into the same netlist,
  including nested blocks.
* The dedicated block editor supports internal component/wire editing, stable
  external pins, labels, order, direction, duplication, import/export and
  nested navigation.  A pin that is still connected in a parent cannot be
  removed until those wires are disconnected.
* Interactions with components *inside* a block while it is instantiated are not
  exposed; open the block editor to change its definition.  Runtime state is
  independent per instance.

## Runtime and platform

* Arch Linux is the tested platform.  Other Linux systems with the same
  libraries should work.
* The sandbox requires bubblewrap and unprivileged user namespaces.  Without
  them PiBench falls back to rlimits and reports `sandbox: false`; this is not
  suitable for untrusted code.
* Compiler and program limits: 2 GiB address space, 256 file descriptors,
  64 MiB output files, 120 s compile timeout.
* Programs run in real time.
* No Python (gpiozero/RPi.GPIO/pigpio/libgpiod) or GDB integration.
* clangd is optional: PiBench detects it, explains how to install it when
  missing, and keeps normal editing/compilation working.  It is not downloaded
  automatically.  Only a generated compilation database is used; project
  documents cannot inject compiler flags or language-server configuration.
* No physical GPIO, SSH, SFTP, remote deployment, Arduino/ESP32/STM32 or 3D
  environment.  The 2D robotics sandbox is implemented; a 3D world is not.

## Packaging

* The Tauri bundle needs the resource layout in INSTALL.md; the supported
  deployment is `scripts/install.sh` / release bundles.
* Imported parts are session-local until written into the component library.

## Robotics sandbox limitations

* The 2D world is kinematic and two-dimensional; there is no tyre, suspension,
  rigid-body collision or 3D model.  Wheel slip is a configured differential
  speed perturbation.
* Paths are centre-lines/strokes.  Curvature is represented by a polyline; the
  simulator does not model road camber, thickness variation or off-map terrain.
* The L298N model is standard-module behaviour.  Measure the real module.
* The actuator battery is a generic DC source; the user must match the real
  robot's chemistry, voltage and capacity if those matter.
* TCS3472 optical response is a linear RGB mapping, not a spectral model.
* ST7066 setup/hold timing is behavioural; the command set and DDRAM are real.
* All absolute distances/speeds need chassis calibration (wheel diameter,
  wheelbase, sensor offsets, motor asymmetry, line threshold).
* Timings are real-time-paced simulated values, not hardware measurements.
