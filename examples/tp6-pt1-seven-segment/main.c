/*
 * TP6 pt 1 - 7-segment display and numberDisplay()
 *
 * Wiring from the supplied code sample (WiringPi numbering):
 *   STB = 0 (physical 11), CLK = 1 (physical 12), DIO = 2 (physical 13)
 *   VCC = 3.3 V, GND = GND.
 * The TP6 photo uses GPIO24/23/18 for the same three signals; both are valid.
 * P[] = DP GFEDCBA, so bit 7 = DP ... bit 0 = A.
 */
#include <wiringPi.h>
#include <stdio.h>

#define stbPin 0
#define clkPin 1
#define dioPin 2

#define LSBFIRST 0
#define MSBFIRST 1
#define STEP_MS 1000

static const unsigned char digits[10] = {
  /*0*/ 0x3F, /*1*/ 0x06, /*2*/ 0x5B, /*3*/ 0x4F, /*4*/ 0x66,
  /*5*/ 0x6D, /*6*/ 0x7D, /*7*/ 0x07, /*8*/ 0x7F, /*9*/ 0x6F
};

static void _shiftOut(unsigned char dataPin, unsigned char clockPin,
                      unsigned char bitOrder, unsigned char val) {
  unsigned char i;
  for (i = 0; i < 8; i++) {
    if (bitOrder == LSBFIRST)
      digitalWrite(dataPin, !!(val & (1 << i)));
    else
      digitalWrite(dataPin, !!(val & (1 << (7 - i))));
    digitalWrite(clockPin, HIGH);
    delayMicroseconds(1);
    digitalWrite(clockPin, LOW);
    delayMicroseconds(1);
  }
}

static void sendCommand(unsigned char value) {
  digitalWrite(stbPin, LOW);
  _shiftOut(dioPin, clkPin, LSBFIRST, value);
  digitalWrite(stbPin, HIGH);
}

static void TM1638_init(void) {
  pinMode(stbPin, OUTPUT);
  pinMode(clkPin, OUTPUT);
  pinMode(dioPin, OUTPUT);
  sendCommand(0x8F); /* display on, maximum brightness */
}

static void numberDisplay(unsigned int num) {
  unsigned char d[4];
  for (int i = 0; i < 4; i++) {
    d[3 - i] = digits[num % 10];
    num /= 10;
  }
  sendCommand(0x40); /* auto-increment */
  digitalWrite(stbPin, LOW);
  _shiftOut(dioPin, clkPin, LSBFIRST, 0xC0); /* grid 0 */
  for (int i = 0; i < 4; i++) {
    _shiftOut(dioPin, clkPin, LSBFIRST, d[i]);
    _shiftOut(dioPin, clkPin, LSBFIRST, 0x00); /* decimal point byte */
  }
  digitalWrite(stbPin, HIGH);
}

int main(void) {
  if (wiringPiSetup() < 0) {
    printf("wiringPi Setup failed!\n");
    return 1;
  }
  TM1638_init();
  for (unsigned int n = 0; n <= 9999; n++) {
    numberDisplay(n);
    printf("numberDisplay(%u)\n", n);
    fflush(stdout);
    delay(STEP_MS);
  }
  return 0;
}
