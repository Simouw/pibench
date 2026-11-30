#!/usr/bin/env bash
# Build the virtual WiringPi static library with a MinGW-w64 toolchain.
#
# Used by the Windows release job and by Windows developers.  Requires `gcc`
# and `ar` from MSYS2's mingw64 environment on PATH.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT/virtual-wiringpi"

CC="${CC:-gcc}"
AR="${AR:-ar}"

mkdir -p build
"$CC" -O2 -Wall -Wextra -Wno-unused-parameter -Iinclude \
  -c src/wiringpi_virtual.c -o build/wiringpi_virtual.o
"$AR" rcs build/libwiringpi.a build/wiringpi_virtual.o

echo "==> built virtual-wiringpi/build/libwiringpi.a with $CC"
