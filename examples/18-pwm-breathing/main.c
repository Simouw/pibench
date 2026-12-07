#include <wiringPi.h>
#include <stdio.h>
#define LED 1
int main(void){wiringPiSetup();pinMode(LED,PWM_OUTPUT);pwmSetMode(PWM_MODE_MS);pwmSetRange(1024);pwmSetClock(32);for(int cycle=0;cycle<4;cycle++){for(int i=0;i<=1024;i+=32){pwmWrite(LED,i);delay(20);}for(int i=1024;i>=0;i-=32){pwmWrite(LED,i);delay(20);}}pwmWrite(LED,0);return 0;}