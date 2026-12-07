#include <wiringPi.h>
#include <softPwm.h>
#include <stdio.h>
#define SPEED_PERCENT 60
#define IN1 0
#define IN2 2
#define EN1 1
#define IN3 4
#define IN4 5
#define EN2 3
int main(void){wiringPiSetup();pinMode(IN1,OUTPUT);pinMode(IN2,OUTPUT);pinMode(IN3,OUTPUT);pinMode(IN4,OUTPUT);softPwmCreate(EN1,0,100);softPwmCreate(EN2,0,100);digitalWrite(IN1,HIGH);digitalWrite(IN2,LOW);digitalWrite(IN3,HIGH);digitalWrite(IN4,LOW);softPwmWrite(EN1,SPEED_PERCENT);softPwmWrite(EN2,SPEED_PERCENT);printf("both motors forward at %d%%\n",SPEED_PERCENT);fflush(stdout);delay(6000);softPwmWrite(EN1,0);softPwmWrite(EN2,0);return 0;}