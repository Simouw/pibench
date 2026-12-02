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
