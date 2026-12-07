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
#include <string.h>
int main(void){wiringPiSetup();fd=wiringPiI2CSetup(LCD);if(fd<0)return 2;init();line(0,"PiBench LCD1602");line(1,"I2C backpack ok");for(int i=0;i<20;i++){delay(400);}cmd(0x01);return 0;}