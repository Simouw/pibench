/*
 * SSD1306 128x64 OLED: real I2C graphics from a C program.
 *
 * The framebuffer is sent with the controller's horizontal addressing mode.
 * Text, pixels, lines, rectangles, a bitmap and a moving element are all
 * drawn here; PiBench renders the resulting framebuffer on the OLED part.
 */
#include <wiringPi.h>
#include <wiringPiI2C.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

#define OLED_W 128
#define OLED_H 64
static int fd;
static uint8_t fb[OLED_W * OLED_H / 8];

static void cmd(uint8_t c) { wiringPiI2CWriteReg8(fd, 0x00, c); }
static void data(uint8_t b) { wiringPiI2CWriteReg8(fd, 0x40, b); }

static void clear(void) { memset(fb, 0, sizeof fb); }
static void pixel(int x, int y, int on) {
  if (x < 0 || x >= OLED_W || y < 0 || y >= OLED_H) return;
  int i = (y / 8) * OLED_W + x;
  if (on) fb[i] |= 1 << (y & 7); else fb[i] &= ~(1 << (y & 7));
}
static void line(int x0, int y0, int x1, int y1) {
  int dx = x1 - x0, dy = y1 - y0;
  int sx = dx < 0 ? -1 : 1, sy = dy < 0 ? -1 : 1;
  dx = dx < 0 ? -dx : dx; dy = dy < 0 ? -dy : dy;
  int err = (dx > dy ? dx : -dy) / 2;
  for (;;) {
    pixel(x0, y0, 1);
    if (x0 == x1 && y0 == y1) break;
    int e2 = err;
    if (e2 > -dx) { err -= dy; x0 += sx; }
    if (e2 < dy) { err += dx; y0 += sy; }
  }
}
static void rect(int x, int y, int w, int h) {
  line(x, y, x + w - 1, y); line(x, y + h - 1, x + w - 1, y + h - 1);
  line(x, y, x, y + h - 1); line(x + w - 1, y, x + w - 1, y + h - 1);
}
/* 5x7 font for the characters used in this example. */
static const uint8_t *glyph(char c) {
  static const uint8_t A[5]={0x7E,0x11,0x11,0x11,0x7E}, B[5]={0x7F,0x49,0x49,0x49,0x36},
    C[5]={0x3E,0x41,0x41,0x41,0x22}, E[5]={0x7F,0x49,0x49,0x49,0x41},
    H[5]={0x7F,0x08,0x08,0x08,0x7F}, I[5]={0x00,0x41,0x7F,0x41,0x00},
    N[5]={0x7F,0x02,0x0C,0x02,0x7F}, O[5]={0x3E,0x41,0x41,0x41,0x3E},
    P[5]={0x7F,0x09,0x09,0x09,0x06}, S[5]={0x46,0x49,0x49,0x49,0x31},
    T[5]={0x01,0x01,0x7F,0x01,0x01}, U[5]={0x3F,0x40,0x40,0x40,0x3F},
    D[5]={0x7F,0x41,0x41,0x22,0x1C}, M[5]={0x7F,0x02,0x04,0x02,0x7F};
  switch (c) {
    case 'A': return A; case 'B': return B; case 'C': return C; case 'D': return D;
    case 'E': return E; case 'H': return H; case 'I': return I; case 'M': return M;
    case 'N': return N; case 'O': return O; case 'P': return P; case 'S': return S;
    case 'T': return T; case 'U': return U; default: return 0;
  }
}
static void text(int x, int y, const char *s) {
  for (; *s; s++) {
    const uint8_t *g = glyph(*s);
    if (g) for (int col = 0; col < 5; col++)
      for (int row = 0; row < 7; row++)
        if (g[col] & (1 << row)) pixel(x + col, y + row, 1);
    x += 6;
  }
}
static void flush(void) {
  cmd(0x21); cmd(0x00); cmd(0x7F);
  cmd(0x22); cmd(0x00); cmd(0x07);
  for (int i = 0; i < (int)sizeof fb; i++) data(fb[i]);
}
static void init(void) {
  cmd(0xAE); cmd(0x20); cmd(0x00); cmd(0xB0); cmd(0xC8); cmd(0x00);
  cmd(0x10); cmd(0x40); cmd(0x81); cmd(0xCF); cmd(0xA1); cmd(0xA6);
  cmd(0xA8); cmd(0x3F); cmd(0xA4); cmd(0xD3); cmd(0x00); cmd(0xD5);
  cmd(0x80); cmd(0xD9); cmd(0xF1); cmd(0xDA); cmd(0x12);
  cmd(0xDB); cmd(0x40); cmd(0x8D); cmd(0x14); cmd(0xAF);
}

int main(void) {
  if (wiringPiSetup() == -1) return 1;
  fd = wiringPiI2CSetup(0x3C);
  if (fd < 0) { printf("SSD1306 not found\n"); return 1; }
  init();
  clear();
  text(8, 4, "PIBENCH");
  rect(7, 2, 58, 13);
  pixel(70, 8, 1); pixel(72, 8, 1); pixel(74, 8, 1);
  line(8, 24, 120, 24);
  rect(8, 30, 30, 18);
  /* a small bitmap (heart) */
  static const uint8_t heart[8] = {0x0C,0x1E,0x3E,0x7C,0x7C,0x3E,0x1E,0x0C};
  for (int r = 0; r < 8; r++)
    for (int c = 0; c < 8; c++)
      if (heart[r] & (1 << c)) pixel(70 + c, 32 + r, 1);
  for (int frame = 0; frame < 24; frame++) {
    rect(8, 54, 108, 8);         /* erase previous bar */
    rect(8, 54, 108, 8);
    for (int x = 12 + (frame % 96); x < 12 + (frame % 96) + 20; x++)
      for (int y = 56; y < 61; y++) pixel(x, y, 1);
    flush();
    delay(80);
  }
  clear();
  flush();
  printf("SSD1306 animation finished\n");
  return 0;
}
