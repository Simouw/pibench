/*
 * Reactive runner: a potentiometer selects one border segment across four
 * TM1638 digits.  ADC code 0..1023 maps to 32 positions:
 * digit = position / 8, segment = position % 8.
 * The sequence starts at digit 0 segment a and walks the digit border.
 */
#include <wiringPi.h>
#include <wiringPiSPI.h>
#include <stdint.h>
#include <stdio.h>
#define STB 3
#define CLK 0
#define DIO 2
static void send(uint8_t b){for(int i=0;i<8;i++){digitalWrite(DIO,(b>>i)&1);digitalWrite(CLK,HIGH);digitalWrite(CLK,LOW);}}
static void display(uint8_t pos,uint8_t v){digitalWrite(STB,LOW);send(0x44);send(0xC0|(pos<<1));send(v);digitalWrite(STB,HIGH);}
int main(void){
  wiringPiSetup();
  pinMode(STB,OUTPUT);pinMode(CLK,OUTPUT);pinMode(DIO,OUTPUT);digitalWrite(STB,HIGH);
  if(wiringPiSPISetup(0,1000000)<0)return 2;
  for(int i=0;i<4;i++)display(i,0);
  for(int n=0;n<120;n++){
    unsigned char b[3]={1,0x80,0};
    wiringPiSPIDataRW(0,b,3);
    int code=((b[1]&3)<<8)|b[2];
    int pos=(code*32)/1024;
    if(pos>31)pos=31;
    for(int i=0;i<4;i++)display(i,0);
    display(pos/8,1<<(pos%8));
    printf("pot=%4d position=%2d digit=%d segment=%d\n",code,pos,pos/8,pos%8);
    fflush(stdout);
    delay(150);
  }
  return 0;
}