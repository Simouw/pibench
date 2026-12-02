/*
 * Multiple DS18B20 sensors on one 1-Wire bus.
 *
 * Both sensors share DQ (GPIO 17) and the same 4.7 kOhm pull-up. The program
 * enumerates their 64-bit ROM addresses with SEARCH ROM, then selects each
 * device with MATCH ROM to read its own scratchpad.
 */
#include <wiringPi.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

#define DQ 0

static void ow_low(void) { pinMode(DQ, OUTPUT); digitalWrite(DQ, LOW); }
static void ow_release(void) { pinMode(DQ, INPUT); }
static int ow_reset(void) {
  ow_low(); delayMicroseconds(480); ow_release();
  delayMicroseconds(70); int p = !digitalRead(DQ);
  delayMicroseconds(410); return p;
}
static void ow_write_bit(int b) {
  ow_low(); delayMicroseconds(b ? 6 : 60); ow_release();
  delayMicroseconds(b ? 64 : 10);
}
static void ow_write_byte(uint8_t v) { for (int i = 0; i < 8; i++) ow_write_bit((v >> i) & 1); }
static int ow_read_bit(void) {
  ow_low(); delayMicroseconds(3); ow_release();
  delayMicroseconds(10); int b = digitalRead(DQ);
  delayMicroseconds(50); return b;
}
static uint8_t ow_read_byte(void) {
  uint8_t v = 0; for (int i = 0; i < 8; i++) if (ow_read_bit()) v |= 1 << i; return v;
}
static uint8_t crc8(const uint8_t *d, int n) {
  uint8_t c = 0; while (n--) { uint8_t b = *d++; for (int i = 0; i < 8; i++) {
    uint8_t m = (c ^ b) & 1; c >>= 1; if (m) c ^= 0x8C; b >>= 1; } } return c;
}

static int search(uint8_t rom[8], int *last_zero) {
  if (!ow_reset()) return 0;
  ow_write_byte(0xF0);
  memset(rom, 0, 8);
  int lz = 0;
  for (int bit = 0; bit < 64; bit++) {
    int b = ow_read_bit();
    int cb = ow_read_bit();
    int dir;
    if (b != cb) dir = b;
    else if (bit < *last_zero) dir = (rom[bit / 8] >> (bit % 8)) & 1;
    else dir = (bit == *last_zero);
    if (b == cb && !dir) lz = bit;
    if (dir) rom[bit / 8] |= 1 << (bit % 8);
    ow_write_bit(dir);
  }
  *last_zero = lz;
  return 1;
}

static int read_sensor(const uint8_t rom[8], float *out) {
  if (!ow_reset()) return 0;
  ow_write_byte(0x55); /* MATCH ROM */
  for (int i = 0; i < 8; i++) ow_write_byte(rom[i]);
  ow_write_byte(0x44);
  delay(800);
  if (!ow_reset()) return 0;
  ow_write_byte(0x55);
  for (int i = 0; i < 8; i++) ow_write_byte(rom[i]);
  ow_write_byte(0xBE);
  uint8_t s[9];
  for (int i = 0; i < 9; i++) s[i] = ow_read_byte();
  if (crc8(s, 8) != s[8]) return 0;
  int16_t raw = (int16_t)(s[0] | (s[1] << 8));
  *out = raw / 16.0;
  return 1;
}

int main(void) {
  wiringPiSetup();
  pinMode(DQ, INPUT);
  uint8_t roms[8][8];
  int count = 0, last_zero = 0;
  while (count < 8 && search(roms[count], &last_zero)) {
    printf("found %02X%02X%02X%02X%02X%02X%02X%02X\n",
      roms[count][0],roms[count][1],roms[count][2],roms[count][3],
      roms[count][4],roms[count][5],roms[count][6],roms[count][7]);
    count++;
    if (last_zero == 0) break;
  }
  for (int n = 0; n < 3; n++) {
    for (int i = 0; i < count; i++) {
      float t = 0;
      if (read_sensor(roms[i], &t))
        printf("sensor %d = %.4f C\n", i + 1, t);
      else
        printf("sensor %d read failed\n", i + 1);
    }
    fflush(stdout);
  }
  return 0;
}
