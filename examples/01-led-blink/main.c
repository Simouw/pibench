/*
 * Example 1 - Blink an LED
 *
 * Circuit : Raspberry Pi GPIO 17 (physical pin 11) -> 220 ohm -> LED -> GND
 *
 * This is ordinary wiringPi code.  On a physical Raspberry Pi:
 *   gcc -O2 -Wall -o blink main.c -lwiringPi
 *   ./blink
 *
 * WiringPi numbering: 0 = BCM 17 = physical pin 11.
 */
#include <wiringPi.h>
#include <stdio.h>

#define LED 0

int main(void) {
  if (wiringPiSetup() == -1) {
    fprintf(stderr, "wiringPiSetup failed\n");
    return 1;
  }
  pinMode(LED, OUTPUT);

  for (int i = 0; i < 20; i++) {
    digitalWrite(LED, i % 2);
    printf("LED %s\n", (i % 2) ? "ON" : "off");
    fflush(stdout);
    delay(500);
  }
  digitalWrite(LED, LOW);
  return 0;
}
