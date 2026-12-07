#include <wiringPi.h>
#include <softPwm.h>
#include <stdio.h>
#define IN1 0
#define IN2 2
#define EN1 1
#define IN3 4
#define IN4 5
#define EN2 3
int main(void){wiringPiSetup();pinMode(IN1,OUTPUT);pinMode(IN2,OUTPUT);pinMode(IN3,OUTPUT);pinMode(IN4,OUTPUT);softPwmCreate(EN1,0,100);softPwmCreate(EN2,0,100);digitalWrite(IN1,HIGH);digitalWrite(IN2,LOW);digitalWrite(IN3,HIGH);digitalWrite(IN4,LOW);for(int cycle=0;cycle<3;cycle++){for(int s=0;s<=100;s+=5){softPwmWrite(EN1,s);softPwmWrite(EN2,s);printf("speed=%d%%\n",s);fflush(stdout);delay(120);}for(int s=100;s>=0;s-=5){softPwmWrite(EN1,s);softPwmWrite(EN2,s);printf("speed=%d%%\n",s);fflush(stdout);delay(120);}}softPwmWrite(EN1,0);softPwmWrite(EN2,0);return 0;}