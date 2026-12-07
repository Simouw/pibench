# Virtual WiringPi

PiBench compiles real C/C++ against a drop-in virtual WiringPi library
(`virtual-wiringpi/`).  The student program is unchanged; every call is sent
over a local socket to the simulation engine.  The library never opens
`/dev/gpiomem`, `/dev/mem`, sysfs GPIO, SPI/I2C device nodes or a network.

## Setup and numbering

| Function | Behaviour |
|---|---|
| `wiringPiSetup()` | wiringPi numbering |
| `wiringPiSetupGpio()` | BCM numbering |
| `wiringPiSetupPhys()` | physical header 1–40 |
| `wiringPiSetupSys()` | mapped to BCM with an explicit diagnostic |
| `wiringPiSetupPinType()` | selects one of the three modes |
| `wiringPiSetupGpioDevice()` | not supported; explicit error |

Invalid pin numbers, power/ground pins used as GPIO, and setup-before-use are
returned as errors and shown in Problems.

## GPIO

* `pinMode`, `digitalWrite`, `digitalRead`, `pullUpDnControl`.
* `pwmWrite`, `pwmSetMode`, `pwmSetRange`, `pwmSetClock` (BCM 12, 13, 18, 19).
* `softPwmCreate`, `softPwmWrite`, `softPwmStop`.
* `wiringPiISR`, `wiringPiISR2`, `wiringPiISRStop`; callbacks run on a dispatch
  thread, so calling `digitalRead()` inside an ISR does not deadlock.
* `delay`, `delayMicroseconds`, `delayMicrosecondsHard`, `millis`, `micros`.
* `digitalRead` of a pin in PWM mode returns the time-averaged level; an
  indeterminate average near 50 % is reported as LOW with a diagnostic, as a
  real polling read would be.

## Bit-banging

* `shiftOut(dPin, cPin, order, val)` and `shiftIn(dPin, cPin, order)`.
* `delayMicroseconds` makes ordinary bit-banged sequences possible.
* The engine decodes a 74HC595 DS/SHCP/STCP sequence and a TM1638 STB/CLK/DIO
  stream at the pin level; these are not API-level shortcuts.

## SPI

`wiringPiSPISetup`, `wiringPiSPISetupMode`, `wiringPiSPIDataRW`.

* Full-duplex transfer; the reply carries the received bytes.
* MCP3008 on a channel performs a 3-byte conversion and samples the connected
  analog nets.
* 74HC595 on a channel latches the shifted byte to its Q outputs.
* Setup fails if no simulated device exists on the channel.

## I2C

`wiringPiI2CSetup`, `wiringPiI2CRead`, `wiringPiI2CWrite`,
`wiringPiI2CWriteReg8/16`, `wiringPiI2CReadReg8/16`.

* The descriptor is the 7-bit address.
* Supported devices and registers:
  * ADS1115 (conversion/config, PGA and single-ended mux),
  * PCF8574 (8-bit latch),
  * MCP23017 (IODIR/OLAT/GPIO/GPPU),
  * MCP4725 (12-bit DAC output),
  * PCA9685 (16 PWM channels),
  * SSD1306 (commands and framebuffer data),
  * LCD1602 with PCF8574 backpack (4-bit HD44780),
  * MPU-6050 (WHO_AM_I, accelerometer, gyroscope).
* Unknown addresses return an explicit error listing the simulated addresses.
* Bus pins are checked for wiring and reported when missing.

## Serial

`serialOpen`, `serialClose`, `serialPutchar`, `serialPuts`, `serialPrintf`,
`serialDataAvail`, `serialGetchar`.

* A `uart-terminal` component is the virtual peer.
* Bytes written by the program appear in the UART panel and console.
* Bytes sent from the UART panel are returned by `serialGetchar`.
* Opening serial without a terminal component fails explicitly.

## Tone

`softToneCreate`, `softToneWrite`, `softToneStop` set the frequency of a buzzer
whose control net is driven by that pin.  `toneWrite` is accepted through the
same path where declared.

## Unsupported APIs

The headers do not silently declare functions that are not implemented.  Some
less common entry points return `-1` and a diagnostic (display, Gertboard,
PiFace, GPIO clock).  There is no camera, USB, audio, DMA or physical device
access.

## Security

The library is linked statically inside the bubblewrap sandbox.  It talks only
to the session Unix socket (or a loopback TCP port on Windows).  It has no host
GPIO, filesystem, credential, device or network access.

## Timing metadata and protocol-level use

The virtual client adds a `gap_us` field to every GPIO RPC.  It is the sum of
`delay()`/`delayMicroseconds()` time requested since the previous RPC, falling
back to local elapsed time when the program used no WiringPi delay.  It
therefore excludes the Unix-socket round trip and remains correct when the host
preempts the process during a 3 us read slot.  The engine uses it only for
timing-sensitive bus models; ordinary GPIO semantics are unchanged.

This is what makes 1-Wire practical through ordinary WiringPi code:

```c
pinMode(DQ, OUTPUT);
digitalWrite(DQ, LOW);
delayMicroseconds(480);
pinMode(DQ, INPUT);          /* release; the external pull-up takes over */
delayMicroseconds(70);
int presence = !digitalRead(DQ);
```

The bus is open drain.  Release the line with `pinMode(DQ, INPUT)` (or write
HIGH while the pin is an input) and fit a 4.7 kOhm pull-up to 3.3 V.  Writing
HIGH while the pin is an output is a push-pull high, not a 1-Wire release.

TM1638 key scanning uses the same rule: call `pinMode(DIO, INPUT)` before
clocking the read bits and return DIO to output afterwards.  The engine follows
the direction and returns the device's open-drain levels.

clangd sees the same headers, include path and language standard as the real
compiler; its `compile_commands.json` is generated by PiBench and never accepts
flags from a project document.

## Linux-style 1-Wire device files

PiBench's sandbox exposes a generated read-only tree at:

```
/sys/bus/w1/devices/
  28-<12 hex>/name
  28-<12 hex>/w1_slave
  28-<12 hex>/temperature
  28-<12 hex>/resolution
  28-<12 hex>/uevent
  w1_bus_master1/w1_master_slaves
  w1_bus_master1/w1_master_slave_count
```

Ordinary `opendir`, `readdir`, `open`, `fopen`, `fgets` and `fclose` calls work.
The tree is created inside the per-run session, bind-mounted read-only into the
sandbox and refreshed from the simulated `OneWireReport`.  It is not the host
`/sys`, needs no root and loads no kernel driver.  `w1_slave` uses the standard
two-line format:

```
90 01 4b 46 7f ff 0c 10 33 : crc=33 YES
90 01 4b 46 7f ff 0c 10 33 t=25000
```

The values follow the simulated ambient temperature, resolution and injected
CRC fault.  Unpowered or removed devices disappear from the directory.  Files
are updated whenever the engine publishes a snapshot, so runtime temperature
changes are visible to the next read.  Bit-banged 1-Wire on the same simulated
bus remains supported; the two paths share the same device model.

The example `22-ds18b20-w1` demonstrates the userspace pattern.  The
`15-multithreaded-hold` project uses this same path from a pthread worker.
