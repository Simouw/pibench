#include <wiringPi.h>
#include <stdint.h>
#include <stdio.h>
#define STB 3
#define CLK 0
#define DIO 2
static const uint8_t SEG[10]={0x3F,0x06,0x5B,0x4F,0x66,0x6D,0x7D,0x07,0x7F,0x6F};
static void send(uint8_t b){for(int i=0;i<8;i++){digitalWrite(DIO,(b>>i)&1);digitalWrite(CLK,HIGH);digitalWrite(CLK,LOW);}}
static void display(uint8_t pos,uint8_t v){digitalWrite(STB,LOW);send(0x44);send(0xC0|(pos<<1));send(v);digitalWrite(STB,HIGH);}
static void numberDisplay(unsigned int n){for(int i=0;i<4;i++){display(i,SEG[n%10]);n/=10;}}
int main(void){wiringPiSetup();pinMode(STB,OUTPUT);pinMode(CLK,OUTPUT);pinMode(DIO,OUTPUT);digitalWrite(STB,HIGH);for(unsigned n=0;n<=9999;n+=137){numberDisplay(n);printf("display=%u\n",n);fflush(stdout);delay(300);}return 0;}