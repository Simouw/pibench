/*
 * Example 4 - Two DC motors with an L293D dual H-bridge
 *
 * Wiring (see the project file):
 *   Pi 5V   -> L293D VCC (pin 16)      Pi GND -> L293D GND (pin 4/5/12/13)
 *   Battery + -> L293D VM (pin 8)      Battery - -> L293D GND
 *   EN1 (pin 1)  tied to 5V
 *   IN1 (pin 2)  -> GPIO 17   IN2 (pin 7)  -> GPIO 27
 *   OUT1/OUT2 -> motor 1
 *   EN2 (pin 9)  -> GPIO 22 (software PWM)
 *   IN3 (pin 10) -> GPIO 23   IN4 (pin 15) -> GPIO 24
 *   OUT3/OUT4 -> motor 2
 *
 * On a physical Raspberry Pi:
 *   gcc -O2 -Wall -o motors main.c -lwiringPi -lpthread
 *   ./motors
 */
#include <wiringPi.h>
#include <softPwm.h>
#include <stdio.h>

#define IN1 0 /* BCM 17 */
#define IN2 2 /* BCM 27 */
#define EN2 3 /* BCM 22 */
#define IN3 4 /* BCM 23 */
#define IN4 5 /* BCM 24 */

static void both(int dir) {
  digitalWrite(IN1, dir > 0 ? HIGH : LOW);
  digitalWrite(IN2, dir > 0 ? LOW : HIGH);
  digitalWrite(IN3, dir > 0 ? HIGH : LOW);
  digitalWrite(IN4, dir > 0 ? LOW : HIGH);
}

int main(void) {
  if (wiringPiSetup() == -1) return 1;

  pinMode(IN1, OUTPUT);
  pinMode(IN2, OUTPUT);
  pinMode(IN3, OUTPUT);
  pinMode(IN4, OUTPUT);
  if (softPwmCreate(EN2, 0, 100) != 0) {
    fprintf(stderr, "softPwmCreate failed\n");
    return 2;
  }

  for (int cycle = 0; cycle < 3; cycle++) {
    printf("-- forward, motor 2 ramps 0..100%% --\n");
    fflush(stdout);
    both(+1);
    for (int d = 0; d <= 100; d += 10) {
      softPwmWrite(EN2, d);
      printf("motor 2 duty %d%%\n", d);
      fflush(stdout);
      delay(120);
    }
    delay(600);

    printf("-- reverse, motor 2 ramps 100..0%% --\n");
    fflush(stdout);
    both(-1);
    for (int d = 100; d >= 0; d -= 10) {
      softPwmWrite(EN2, d);
      printf("motor 2 duty %d%%\n", d);
      fflush(stdout);
      delay(120);
    }
    delay(600);

    printf("-- stop (brake) --\n");
    fflush(stdout);
    digitalWrite(IN1, LOW);
    digitalWrite(IN2, LOW);
    digitalWrite(IN3, LOW);
    digitalWrite(IN4, LOW);
    delay(800);
  }

  softPwmWrite(EN2, 0);
  softPwmStop(EN2);
  return 0;
}
