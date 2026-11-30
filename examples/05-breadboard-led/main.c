/*
 * Example 5 - Breadboard wiring
 *
 * The LED is not wired directly to the Pi: the program drives GPIO 17 into
 * row 30 of the breadboard, the resistor and LED are inserted across rows,
 * and the return path goes through row 1 to GND.  The simulator uses the
 * breadboard part's real internal row buses, so the current only flows when
 * both legs are in the same row (or connected by a wire).
 *
 * On a physical Raspberry Pi the wiring is identical; only the physical
 * breadboard replaces the virtual one.
 */
#include <wiringPi.h>
#include <stdio.h>

#define LED 0

int main(void) {
  if (wiringPiSetup() == -1) return 1;
  pinMode(LED, OUTPUT);
  for (int i = 0; i < 10; i++) {
    digitalWrite(LED, i % 2);
    printf("breadboard LED %s\n", (i % 2) ? "ON" : "off");
    fflush(stdout);
    delay(600);
  }
  digitalWrite(LED, LOW);
  return 0;
}
