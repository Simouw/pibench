#include <wiringPi.h>
#include <dirent.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
static char path[512];
static int find(void){DIR*d=opendir("/sys/bus/w1/devices");if(!d)return 0;struct dirent*e;while((e=readdir(d))){if(strncmp(e->d_name,"28-",3)==0){snprintf(path,sizeof path,"/sys/bus/w1/devices/%s/w1_slave",e->d_name);closedir(d);return 1;}}closedir(d);return 0;}
static int read_temp(float*c){if(!path[0]&&!find())return 0;FILE*f=fopen(path,"r");if(!f)return 0;char l[256];int ok=0;if(fgets(l,sizeof l,f)&&strstr(l,"YES")&&fgets(l,sizeof l,f)){char*t=strstr(l,"t=");if(t){*c=atoi(t+2)/1000.0f;ok=1;}}fclose(f);return ok;}
int main(void){wiringPiSetup();pinMode(7,INPUT);if(!find()){printf("no 1-Wire device\n");return 2;}for(int i=0;i<20;i++){float c=0;if(read_temp(&c))printf("%.3f C\n",c);else printf("read failed\n");fflush(stdout);delay(500);}return 0;}