#include <wiringPi.h>
#include <stdio.h>

int main(void) {
  if (wiringPiSetup() == -1) return 1;
  pinMode(0, OUTPUT); pinMode(2, OUTPUT); pinMode(3, OUTPUT);
  for (int i = 0; i < 8; i++) {
    digitalWrite(0, (i >> 0) & 1);
    digitalWrite(2, (i >> 1) & 1);
    digitalWrite(3, (i >> 2) & 1);
    printf("A=%d B=%d Cin=%d -> sum/carry LEDs\n", i & 1, (i >> 1) & 1, (i >> 2) & 1);
    fflush(stdout);
    delay(700);
  }
  return 0;
}
