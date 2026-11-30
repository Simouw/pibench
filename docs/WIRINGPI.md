# Virtual WiringPi

`virtual-wiringpi/` is a drop-in implementation of the WiringPi C API that
forwards every GPIO operation to the PiBench simulation engine.  It is linked
**instead of** the system wiringPi when a program is built inside PiBench; it does
not replace or modify any installed library and it never opens `/dev/gpiomem`,
`/dev/mem` or sysfs GPIO.

The API contract and the pin tables follow WiringPi 3.20
(<https://github.com/WiringPi/WiringPi>), which is LGPL-3.0-or-later.  The
headers retain the original licence notice; the implementation is new
(GPL-3.0-or-later).

## Build

```bash
make -C virtual-wiringpi          # build/libwiringpi.a and build/libwiringpi.so
sudo make -C virtual-wiringpi install   # optional, /usr/local
```

Inside PiBench the static archive is linked into the sandboxed binary, so the
child needs no shared-library path.

## Compiling a program manually

```bash
gcc -O2 -Wall -I virtual-wiringpi/include main.c \
    virtual-wiringpi/build/libwiringpi.a -pthread -lm -o program
PIBENCH_SOCKET=/path/to/engine.sock ./program
```

If `PIBENCH_SOCKET` is not set, every setup call fails with a clear message: this
library cannot drive real hardware.

## API matrix

| Function | Status | Notes |
|---|---|---|
| `wiringPiSetup` | ✅ | wiringPi numbering, 40-pin rev 2 table |
| `wiringPiSetupGpio` | ✅ | BCM numbering |
| `wiringPiSetupPhys` | ✅ | physical 1–40; power/ground pins rejected with a diagnostic |
| `wiringPiSetupSys` | ⚠️ | mapped to BCM numbering with an info diagnostic (no sysfs backend) |
| `pinMode` | ✅ | INPUT, OUTPUT, PWM_OUTPUT, SOFT_PWM_OUTPUT, PM_OFF; others diagnosed |
| `digitalWrite` | ✅ | stores the latch; drives only in OUTPUT/SOFT_PWM mode |
| `digitalRead` | ✅ | solved level; floating/undriven nets diagnosed |
| `pullUpDnControl` | ✅ | PUD_OFF/UP/DOWN, 50 kΩ |
| `delay` | ✅ | `nanosleep`, EINTR-safe |
| `delayMicroseconds` | ✅ | busy-wait < 100 µs, `nanosleep` above |
| `delayMicrosecondsHard` | ✅ | busy-wait |
| `millis`, `micros`, `piMicros64` | ✅ | monotonic since library load |
| `pwmWrite` | ✅ | hardware PWM on BCM 12/13/18/19 only |
| `pwmSetMode` | ✅ | MS/BAL accepted; both use the same average model |
| `pwmSetRange` | ✅ | 1–65536, default 1024 |
| `pwmSetClock` | ✅ | divisor 1–4095, default 2 |
| `softPwmCreate/Write/Stop` | ✅ | software PWM modelled at 100 Hz, range checked |
| `wiringPiISR` | ✅ | edge modes, requires INPUT, timestamped engine edges |
| `wiringPiISR2` | ✅ | status struct + microsecond debounce |
| `wiringPiISRStop` | ✅ | removes the handler |
| `digitalWriteByte` / `digitalReadByte` | ✅ | low 8 wiringPi pins |
| `piHiPri` | ⚠️ | returns 0; scheduling priority is not meaningful in the sandbox |
| `piThreadCreate`, `piLock`, `piUnlock` | ✅ | real pthreads / mutexes |
| `piBoardId`, `piGpioLayout`, `piBoard40Pin` | ✅ | reports a Pi 4B, 40-pin header |
| `wpiPinToGpio`, `physPinToGpio` | ✅ | same tables as the engine |
| `analogRead`/`analogWrite` | ❌ | explicit runtime diagnostic, returns 0 |
| I2C (`wiringPiI2C*`) | ❌ | headers provided; runtime diagnostic, returns -1 |
| SPI (`wiringPiSPI*`) | ❌ | headers provided; runtime diagnostic |
| serial (`serial*`) | ❌ | headers provided; runtime diagnostic |
| softTone (`softTone*`) | ❌ | headers provided; runtime diagnostic |
| `pwmToneWrite`, `pinModeAlt`, `getAlt`, `setPadDrive` | ❌ | runtime diagnostic |
| `waitForInterrupt2`, `pulseIn`, `frequencyIn` | ❌ | not declared in the V0 header; link error is explicit |

“❌” functions are not silently accepted: they print a diagnostic to stderr and
report it to the UI.  They exist so that programs which merely *link* against
them still build, but a call is never a silent no-op.

## Pin numbering

WiringPi numbering (`wiringPiSetup`) maps 0–31 to BCM channels.  BCM 28–31
(wiringPi 17–20) exist only on the P5 header of early boards and are **not
available** on the simulated 40-pin header; PiBench reports them instead of
driving a pin that does not exist.

| phys | BCM | wPi | function | | phys | BCM | wPi | function |
|---:|---:|---:|---|---|---:|---:|---:|---|
| 1 | – | – | 3V3 | | 21 | 9 | 13 | GPIO9 |
| 2 | – | – | 5V | | 22 | 25 | 6 | GPIO25 |
| 3 | 2 | 8 | GPIO2 / SDA1 | | 23 | 11 | 14 | GPIO11 / SCLK |
| 4 | – | – | 5V | | 24 | 8 | 10 | GPIO8 / CE0 |
| 5 | 3 | 9 | GPIO3 / SCL1 | | 25 | – | – | GND |
| 6 | – | – | GND | | 26 | 7 | 11 | GPIO7 / CE1 |
| 7 | 4 | 7 | GPIO4 | | 27 | 0 | 30 | GPIO0 / ID_SD |
| 8 | 14 | 15 | GPIO14 / TXD | | 28 | 1 | 31 | GPIO1 / ID_SC |
| 9 | – | – | GND | | 29 | 5 | 21 | GPIO5 |
| 10 | 15 | 16 | GPIO15 / RXD | | 30 | – | – | GND |
| 11 | 17 | **0** | GPIO17 | | 31 | 6 | 22 | GPIO6 |
| 12 | 18 | **1** | GPIO18 / PWM0 | | 32 | 12 | 26 | GPIO12 / PWM1 |
| 13 | 27 | **2** | GPIO27 | | 33 | 13 | 23 | GPIO13 / PWM1 |
| 14 | – | – | GND | | 34 | – | – | GND |
| 15 | 22 | 3 | GPIO22 | | 35 | 19 | 24 | GPIO19 / PWM1 |
| 16 | 23 | 4 | GPIO23 | | 36 | 16 | 27 | GPIO16 |
| 17 | – | – | 3V3 | | 37 | 26 | 25 | GPIO26 |
| 18 | 24 | 5 | GPIO24 | | 38 | 20 | 28 | GPIO20 |
| 19 | 10 | 12 | GPIO10 / MOSI | | 39 | – | – | GND |
| 20 | – | – | GND | | 40 | 21 | 29 | GPIO21 |

Only one PWM1 pin (12/13/19) can be active at a time on real hardware; V0 allows
any of them and documents the simplification.

## PWM semantics

* `pwmWrite(pin, value)` sets `duty = value / range` on a PWM-capable pin.
* Frequency is `19.2 MHz / (clock × range)` in MS mode.  Defaults: range 1024,
  clock 2 → 9.375 kHz.
* `pwmSetMode(PWM_MODE_BAL)` is accepted; V0 uses the same average model.
* Software PWM uses a 100 Hz model with the configured range (default 100).
* Writing PWM to a non-PWM pin returns an error with the list of valid pins.

## Interrupts

```c
int wiringPiISR(int pin, int edge, void (*fn)(void));
```

* The pin must be in `INPUT` mode; otherwise the call fails with a diagnostic.
* `INT_EDGE_RISING`, `FALLING`, `BOTH` are supported; `INT_EDGE_SETUP` is
  treated as `BOTH` for a new registration.
* Callbacks run on a dedicated thread inside the student process.
* Events carry the engine's microsecond timestamp; debounce is applied in the
  engine (`wiringPiISR2` passes `debounce_period_us`).

## Timing

`delay`/`delayMicroseconds` use the host monotonic clock, exactly as the real
library does on a Raspberry Pi.  Simulation timestamps are taken by the engine
when the operation arrives, so a program's own timing and the analyser share a
consistent clock.  Nothing is accelerated: a `delay(500)` really sleeps 500 ms.

## Known deviations from physical hardware

* No electrical loading of a GPIO by the measurement itself.
* A single `digitalRead` of a PWM signal returns the time-averaged level
  (hence “indeterminate” around 50 %).
* No pin slew rates, debounce in hardware, or propagation delays.
* `piHiPri` does not change scheduling.
* Unsupported subsystems fail with explicit diagnostics rather than emulating
  partial hardware.
