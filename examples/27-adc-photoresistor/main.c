#include <wiringPi.h>
#include <wiringPiSPI.h>
#include <stdio.h>
int main(void){wiringPiSetup();if(wiringPiSPISetup(0,1000000)<0)return 2;for(int i=0;i<30;i++){unsigned char b[3]={1,0x80,0};wiringPiSPIDataRW(0,b,3);int c=((b[1]&3)<<8)|b[2];printf("ADC %4d %.3f V\n",c,c*3.3/1023.0);fflush(stdout);delay(300);}return 0;}