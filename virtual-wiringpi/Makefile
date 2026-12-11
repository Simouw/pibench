# PiBench virtual WiringPi
#
# Builds a drop-in replacement for wiringPi that forwards GPIO operations to
# the PiBench simulation engine over a Unix domain socket.
#
# Usage in a student program:
#   gcc -I include main.c -L build -lwiringpi_virtual -pthread -o main
#   PIBENCH_SOCKET=/path/to/sock ./main

CC      ?= cc
CFLAGS  ?= -O2 -g -Wall -Wextra -Wno-unused-parameter
CPPFLAGS += -Iinclude -pthread -fPIC
LDFLAGS += -pthread

BUILD   := build
SRC     := src/wiringpi_virtual.c
OBJ     := $(BUILD)/wiringpi_virtual.o
STATIC  := $(BUILD)/libwiringpi.a
SHARED  := $(BUILD)/libwiringpi.so
TRACE   := $(BUILD)/libpibench_trace.so

.PHONY: all clean install

all: $(STATIC) $(SHARED) $(TRACE)

$(BUILD):
	mkdir -p $(BUILD)

$(OBJ): $(SRC) include/wiringPi.h include/softPwm.h third_party/jsmn.h | $(BUILD)
	$(CC) $(CPPFLAGS) $(CFLAGS) -c $< -o $@

$(STATIC): $(OBJ)
	$(AR) rcs $@ $^

$(SHARED): $(OBJ)
	$(CC) -shared $(LDFLAGS) -o $@ $^

$(TRACE): src/pibench_trace.c | $(BUILD)
	$(CC) -O2 -g -Wall -Wextra -fPIC -shared -o $@ $< -ldl

install: all
	install -d $(DESTDIR)/usr/local/lib $(DESTDIR)/usr/local/include
	install -m644 $(STATIC) $(DESTDIR)/usr/local/lib/libwiringpi.a
	install -m755 $(SHARED) $(DESTDIR)/usr/local/lib/libwiringpi.so
	install -m755 $(TRACE) $(DESTDIR)/usr/local/lib/libpibench_trace.so
	install -m644 include/wiringPi.h include/softPwm.h include/wiringPiI2C.h \
		include/wiringPiSPI.h include/wiringSerial.h include/softTone.h \
		$(DESTDIR)/usr/local/include/

clean:
	rm -rf $(BUILD)
