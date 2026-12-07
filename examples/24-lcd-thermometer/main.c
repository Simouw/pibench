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
#include <dirent.h>
#include <stdlib.h>
#include <string.h>
static char path[512];
static int find(void){DIR*d=opendir("/sys/bus/w1/devices");if(!d)return 0;struct dirent*e;while((e=readdir(d))){if(strncmp(e->d_name,"28-",3)==0){snprintf(path,sizeof path,"/sys/bus/w1/devices/%s/w1_slave",e->d_name);closedir(d);return 1;}}closedir(d);return 0;}
static int temp(float*c){if(!path[0]&&!find())return 0;FILE*f=fopen(path,"r");if(!f)return 0;char l[256];int ok=0;if(fgets(l,sizeof l,f)&&fgets(l,sizeof l,f)){char*t=strstr(l,"t=");if(t){*c=atoi(t+2)/1000.0f;ok=1;}}fclose(f);return ok;}
int main(void){wiringPiSetup();fd=wiringPiI2CSetup(LCD);if(fd<0)return 2;init();line(0,"Thermometer");for(int i=0;i<30;i++){float c=0;char b[32];if(temp(&c))snprintf(b,sizeof b,"Temp %6.2f C",c);else snprintf(b,sizeof b,"Sensor missing");line(1,b);delay(500);}cmd(0x01);return 0;}