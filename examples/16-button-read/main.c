#include <wiringPi.h>
#include <stdio.h>
#define BUTTON 0
int main(void){wiringPiSetup();pinMode(BUTTON,INPUT);pullUpDnControl(BUTTON,PUD_UP);for(int i=0;i<40;i++){printf("button=%d\n",digitalRead(BUTTON));fflush(stdout);delay(200);}return 0;}