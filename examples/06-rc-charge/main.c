/*
 * Example 6 - RC charge and discharge
 *
 * Circuit:
 *   GPIO 17 (physical 11) -> 1 kOhm -> node A -> 10 uF -> GND
 *
 * The capacitor voltage is solved by ngspice; the program only drives the
 * GPIO.  The Scope tab shows the analog traces (node A, the GPIO and the
 * resistor terminals).  With R = 1 kOhm and C = 10 uF, tau = 10 ms.
 *
 * On a physical Raspberry Pi:
 *   gcc -O2 -Wall -o rc main.c -lwiringPi
 *   ./rc
 */
#include <wiringPi.h>
#include <stdio.h>

#define RC_PIN 0 /* BCM 17 */

int main(void) {
  if (wiringPiSetup() == -1) return 1;
  pinMode(RC_PIN, OUTPUT);

  for (int cycle = 0; cycle < 3; cycle++) {
    printf("PHASE charge\n");
    fflush(stdout);
    digitalWrite(RC_PIN, HIGH);
    delay(500);
    printf("PHASE discharge\n");
    fflush(stdout);
    digitalWrite(RC_PIN, LOW);
    delay(500);
  }
  return 0;
}
