#include <wiringPi.h>
#include <wiringPiI2C.h>
#include <stdio.h>
#include <string.h>
#define LCD 0x27
static int fd;
static void nib(int n,int rs){int b=0x08|(rs?1:0);wiringPiI2CWrite(fd,b|((n&15)<<4)|4);wiringPiI2CWrite(fd,b|((n&15)<<4));}
static void cmd(int c){nib((c>>4)&15,0);nib(c&15,0);}static void data(int c){nib((c>>4)&15,1);nib(c&15,1);}
static void init(void){delay(50);nib(3,0);delay(5);nib(3,0);delay(5);cmd(0x28);cmd(0x0C);cmd(0x06);cmd(0x01);delay(2);}
static void line(int row,const char*s){cmd(0x80|(row?0x40:0));for(int i=0;i<16;i++)data(i<(int)strlen(s)?s[i]:' ');}
#define TRIG 0
#define ECHO 2
static int distance(float*cm){digitalWrite(TRIG,LOW);delayMicroseconds(2);digitalWrite(TRIG,HIGH);delayMicroseconds(10);digitalWrite(TRIG,LOW);unsigned long t=micros();while(!digitalRead(ECHO)){if(micros()-t>30000)return 0;}t=micros();while(digitalRead(ECHO)){if(micros()-t>30000)return 0;}unsigned long w=micros()-t;if(w<20)return 0;*cm=w/58.0f;return 1;}
int main(void){wiringPiSetup();pinMode(TRIG,OUTPUT);pinMode(ECHO,INPUT);fd=wiringPiI2CSetup(LCD);if(fd<0)return 2;init();for(int i=0;i<30;i++){float cm=0;char b[32];if(distance(&cm))snprintf(b,sizeof b,"Dist %6.1f cm",cm);else snprintf(b,sizeof b,"No echo");line(1,b);line(0,"Ultrasonic");delay(250);}cmd(0x01);return 0;}