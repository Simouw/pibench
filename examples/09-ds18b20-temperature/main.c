/*
 * DS18B20 1-Wire temperature acquisition.
 *
 * DQ is GPIO 17 (wiringPi 0, physical pin 11). The bus needs a 4.7 kOhm
 * pull-up to 3.3 V. Everything below is ordinary wiringPi bit-banging: the
 * temperature is read from the sensor's scratchpad over the real simulated
 * 1-Wire bus, not from a shortcut API.
 */
#include <wiringPi.h>
#include <stdint.h>
#include <stdio.h>

#define DQ 0

static void ow_low(void) { pinMode(DQ, OUTPUT); digitalWrite(DQ, LOW); }
static void ow_release(void) { pinMode(DQ, INPUT); }

static int ow_reset(void) {
  ow_low();
  delayMicroseconds(480);
  ow_release();
  delayMicroseconds(70);
  int present = !digitalRead(DQ);
  delayMicroseconds(410);
  return present;
}

static void ow_write_bit(int bit) {
  ow_low();
  delayMicroseconds(bit ? 6 : 60);
  ow_release();
  delayMicroseconds(bit ? 64 : 10);
}

static void ow_write_byte(uint8_t value) {
  for (int i = 0; i < 8; i++) ow_write_bit((value >> i) & 1);
}

static int ow_read_bit(void) {
  ow_low();
  delayMicroseconds(3);
  ow_release();
  delayMicroseconds(10);
  int bit = digitalRead(DQ);
  delayMicroseconds(50);
  return bit;
}

static uint8_t ow_read_byte(void) {
  uint8_t value = 0;
  for (int i = 0; i < 8; i++) if (ow_read_bit()) value |= 1 << i;
  return value;
}

static uint8_t crc8(const uint8_t *data, int len) {
  uint8_t crc = 0;
  while (len--) {
    uint8_t b = *data++;
    for (int i = 0; i < 8; i++) {
      uint8_t mix = (crc ^ b) & 1;
      crc >>= 1;
      if (mix) crc ^= 0x8C;
      b >>= 1;
    }
  }
  return crc;
}

int main(void) {
  if (wiringPiSetup() == -1) return 1;
  pinMode(DQ, INPUT);

  if (!ow_reset()) {
    printf("No 1-Wire device on DQ (check the 4.7k pull-up and wiring)\n");
    return 2;
  }
  ow_write_byte(0x33); /* READ ROM */
  uint8_t rom[8];
  for (int i = 0; i < 8; i++) rom[i] = ow_read_byte();
  printf("ROM %02X%02X%02X%02X%02X%02X%02X%02X crc=%s\n",
         rom[0], rom[1], rom[2], rom[3], rom[4], rom[5], rom[6], rom[7],
         crc8(rom, 7) == rom[7] ? "ok" : "bad");

  for (int n = 0; n < 5; n++) {
    if (!ow_reset()) break;
    ow_write_byte(0xCC); /* SKIP ROM: one device on the bus */
    ow_write_byte(0x44); /* CONVERT T */
    delay(800);          /* 12-bit conversion time */
    if (!ow_reset()) break;
    ow_write_byte(0xCC);
    ow_write_byte(0xBE); /* READ SCRATCHPAD */
    uint8_t s[9];
    for (int i = 0; i < 9; i++) s[i] = ow_read_byte();
    int16_t raw = (int16_t)(s[0] | (s[1] << 8));
    printf("%.4f C  config=%02X crc=%s\n", raw / 16.0, s[4],
           crc8(s, 8) == s[8] ? "ok" : "bad");
    fflush(stdout);
  }
  return 0;
}
