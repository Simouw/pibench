#!/usr/bin/env bash
# Build only the static virtual WiringPi archive (Linux/macOS).
#
# The shared library is convenient for manual experiments, but PiBench always
# links the archive into student programs.  On macOS `make` cannot build the
# .so target, so releases use this script everywhere.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT/virtual-wiringpi"

CC="${CC:-cc}"
AR="${AR:-ar}"
CFLAGS="${CFLAGS:--O2 -g -Wall -Wextra -Wno-unused-parameter}"

mkdir -p build
$CC $CFLAGS -Iinclude -pthread -fPIC -c src/wiringpi_virtual.c \
  -o build/wiringpi_virtual.o
$AR rcs build/libwiringpi.a build/wiringpi_virtual.o

echo "==> built virtual-wiringpi/build/libwiringpi.a with $CC"
