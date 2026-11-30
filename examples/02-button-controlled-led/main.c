/*
 * Example 2 - Read a push button and control an LED
 *
 * Circuit:
 *   GPIO 27 (physical pin 13) -> button -> GND   (internal pull-up)
 *   GPIO 17 (physical pin 11) -> 220 ohm -> LED -> GND
 *
 * On a physical Raspberry Pi:
 *   gcc -O2 -Wall -o button main.c -lwiringPi
 *   ./button
 */
#include <wiringPi.h>
#include <stdio.h>

#define LED    0   /* BCM 17 */
#define BUTTON 2   /* BCM 27 */

int main(void) {
  if (wiringPiSetup() == -1) return 1;

  pinMode(LED, OUTPUT);
  pinMode(BUTTON, INPUT);
  pullUpDnControl(BUTTON, PUD_UP);

  for (;;) {
    int pressed = (digitalRead(BUTTON) == LOW);
    digitalWrite(LED, pressed ? HIGH : LOW);
    printf("button %s -> LED %s\n", pressed ? "PRESSED " : "released", pressed ? "ON" : "off");
    fflush(stdout);
    delay(100);
  }
}
