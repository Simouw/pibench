/*
 * TM1638 key scan and display.
 *
 * STB/CLK/DIO are ordinary GPIOs. Writing uses the real serial protocol;
 * pressed keys are read back through DIO after the 0x42 read-key command.
 * Click and hold the virtual keys in the inspector or on the module.
 */
#include <wiringPi.h>
#include <stdint.h>
#include <stdio.h>

#define STB 3   /* wPi 3 = BCM 22 = physical 15 */
#define CLK 0   /* wPi 0 = BCM 17 = physical 11 */
#define DIO 2   /* wPi 2 = BCM 27 = physical 13 */

static void send(uint8_t b) {
  for (int i = 0; i < 8; i++) {
    digitalWrite(DIO, (b >> i) & 1);
    digitalWrite(CLK, HIGH);
    digitalWrite(CLK, LOW);
  }
}
static uint8_t receive(void) {
  uint8_t v = 0;
  pinMode(DIO, INPUT);
  digitalWrite(DIO, HIGH);
  for (int i = 0; i < 8; i++) {
    digitalWrite(CLK, LOW);
    if (digitalRead(DIO)) v |= 1 << i;
    digitalWrite(CLK, HIGH);
  }
  pinMode(DIO, OUTPUT);
  digitalWrite(DIO, LOW);
  return v;
}
static void display(uint8_t pos, uint8_t value) {
  digitalWrite(STB, LOW);
  send(0x44);
  send(0xC0 | (pos << 1));
  send(value);
  digitalWrite(STB, HIGH);
}
static unsigned scan(void) {
  digitalWrite(STB, LOW);
  send(0x42);
  uint8_t b[4];
  for (int i = 0; i < 4; i++) b[i] = receive();
  digitalWrite(STB, HIGH);
  unsigned mask = 0;
  for (int i = 0; i < 4; i++) {
    if (b[i] & 0x04) mask |= 1u << (i * 2);
    if (b[i] & 0x40) mask |= 1u << (i * 2 + 1);
  }
  return mask;
}
static const uint8_t SEG[10] = {0x3F,0x06,0x5B,0x4F,0x66,0x6D,0x7D,0x07,0x7F,0x6F};

int main(void) {
  wiringPiSetup();
  pinMode(STB, OUTPUT); pinMode(CLK, OUTPUT); pinMode(DIO, OUTPUT);
  digitalWrite(STB, HIGH);
  unsigned last = 0;
  int count = 0;
  for (int n = 0; n < 400; n++) {
    unsigned now = scan();
    if (now != last) {
      if (now && now != last) count++;
      printf("keys=%02X count=%d\n", now, count);
      fflush(stdout);
      last = now;
    }
    /* show the number of key presses on digit 7 and the mask on digit 0 */
    display(0, (count / 10) % 10 >= 0 ? SEG[(count / 10) % 10] : 0);
    display(1, SEG[count % 10]);
    display(2, SEG[(now & 0xF) % 10]);
    display(3, (now >> 4) ? 0x40 : 0);
    delay(50);
  }
  return 0;
}
