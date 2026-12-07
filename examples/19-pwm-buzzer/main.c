#include <wiringPi.h>
#include <stdio.h>
#define BZ 1
int main(void){wiringPiSetup();pinMode(BZ,PWM_OUTPUT);pwmSetMode(PWM_MODE_MS);pwmSetRange(1024);pwmSetClock(32);for(int cycle=0;cycle<6;cycle++){int duty=(cycle%2)?204:512;printf("duty=%d/1024\n",duty);fflush(stdout);pwmWrite(BZ,duty);delay(1000);}pwmWrite(BZ,0);return 0;}