/*
 * Example 3 - LED brightness with hardware PWM
 *
 * Circuit: GPIO 18 (physical pin 12) -> 220 ohm -> LED -> GND
 * GPIO 18 is PWM channel 0 on the 40-pin header.
 *
 * On a physical Raspberry Pi:
 *   gcc -O2 -Wall -o pwm main.c -lwiringPi
 *   ./pwm
 */
#include <wiringPi.h>
#include <stdio.h>

#define LED 1 /* wiringPi 1 = BCM 18 = physical pin 12 */

int main(void) {
  if (wiringPiSetup() == -1) return 1;

  pinMode(LED, PWM_OUTPUT);
  pwmSetMode(PWM_MODE_MS);
  pwmSetRange(1024);
  pwmSetClock(2); /* 19.2 MHz / (2 * 1024) = 9375 Hz */

  for (int cycle = 0; cycle < 3; cycle++) {
    for (int v = 0; v <= 1024; v += 32) {
      pwmWrite(LED, v);
      printf("duty %3d/1024 (%3d%%)\n", v, (v * 100) / 1024);
      fflush(stdout);
      delay(35);
    }
    for (int v = 1024; v >= 0; v -= 32) {
      pwmWrite(LED, v);
      printf("duty %3d/1024 (%3d%%)\n", v, (v * 100) / 1024);
      fflush(stdout);
      delay(35);
    }
  }
  pwmWrite(LED, 0);
  return 0;
}
