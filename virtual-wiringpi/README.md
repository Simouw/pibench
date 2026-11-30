# virtual-wiringpi

A drop-in WiringPi implementation that sends GPIO operations to the PiBench
simulation engine over a Unix domain socket.  It never touches host GPIO
devices and never replaces a system wiringPi installation.

* `include/` — API-compatible headers (WiringPi 3.20 API, LGPL notice retained)
* `src/wiringpi_virtual.c` — implementation
* `third_party/jsmn.h` — MIT JSON tokenizer
* `COPYING.LESSER` — licence of the original WiringPi headers

Build: `make` → `build/libwiringpi.a` and `build/libwiringpi.so`.

Manual use:

```bash
gcc -I include main.c build/libwiringpi.a -pthread -lm -o program
PIBENCH_SOCKET=/run/pibench/run.sock ./program
```

See `../docs/WIRINGPI.md` for the API matrix and numbering tables.
