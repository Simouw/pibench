/*
 * TP6 pt 4 - Reactive runner, one segment on one digit
 *
 * The assignment code uses ADC_CS=0, ADC_DIO=1, ADC_CLK=2 for a standalone
 * ADC circuit.  The reactive runner also needs the TM1638, so the ADC pins are
 * moved to CS=3, DIO=0, CLK=2; the TM1638 keeps the photo's STB=5, CLK=4,
 * DIO=1.  The protocol is unchanged.
 *
 * Pot ADC code 0..255 -> one of the eight segments a,b,c,d,e,f,g,dp on digit 0.
 */
#include <wiringPi.h>
#include <stdint.h>
#include <stdio.h>
typedef unsigned char uchar;
#define TM_STB 5
#define TM_CLK 4
#define TM_DIO 1
static void writeByte(uint8_t v){ shiftOut(TM_DIO,TM_CLK,LSBFIRST,v); }
static void displayOn(void){digitalWrite(TM_STB,LOW);writeByte(0x8F);digitalWrite(TM_STB,HIGH);}
static void displayOneSegment(int digit,int segment){
  digitalWrite(TM_STB,LOW);
  writeByte(0x40); writeByte(0xC0);
  for(int i=0;i<8;i++) writeByte(i==digit*2 ? (1u<<segment) : 0);
  digitalWrite(TM_STB,HIGH);
}

#define ADC_CS  3
#define ADC_DIO 0
#define ADC_CLK 2

static uchar get_ADC_Result(void) {
  uchar i, dat1 = 0, dat2 = 0;
  digitalWrite(ADC_CS, 0);
  digitalWrite(ADC_CLK, 0);
  digitalWrite(ADC_DIO, 1); delayMicroseconds(2);
  digitalWrite(ADC_CLK, 1); delayMicroseconds(2);
  digitalWrite(ADC_CLK, 0);
  digitalWrite(ADC_DIO, 1); delayMicroseconds(2);
  digitalWrite(ADC_CLK, 1); delayMicroseconds(2);
  digitalWrite(ADC_CLK, 0);
  digitalWrite(ADC_DIO, 0); delayMicroseconds(2);
  digitalWrite(ADC_CLK, 1);
  digitalWrite(ADC_DIO, 1); delayMicroseconds(2);
  digitalWrite(ADC_CLK, 0);
  digitalWrite(ADC_DIO, 1); delayMicroseconds(2);
  for (i = 0; i < 8; i++) {
    digitalWrite(ADC_CLK, 1); delayMicroseconds(2);
    digitalWrite(ADC_CLK, 0); delayMicroseconds(2);
    pinMode(ADC_DIO, INPUT);
    dat1 = (uchar)((dat1 << 1) | digitalRead(ADC_DIO));
  }
  for (i = 0; i < 8; i++) {
    dat2 = (uchar)(dat2 | ((uchar)digitalRead(ADC_DIO) << i));
    digitalWrite(ADC_CLK, 1); delayMicroseconds(2);
    digitalWrite(ADC_CLK, 0); delayMicroseconds(2);
  }
  digitalWrite(ADC_CS, 1);
  pinMode(ADC_DIO, OUTPUT);
  return (dat1 == dat2) ? dat1 : 0;
}

int main(void) {
  wiringPiSetup();
  pinMode(TM_STB, OUTPUT); pinMode(TM_CLK, OUTPUT); pinMode(TM_DIO, OUTPUT);
  digitalWrite(TM_STB, HIGH); displayOn();
  pinMode(ADC_CS, OUTPUT); pinMode(ADC_CLK, OUTPUT); pinMode(ADC_DIO, OUTPUT);
  for (int n = 0; n < 120; n++) {
    int code = get_ADC_Result();
    int segment = (code * 8) / 256;
    if (segment > 7) segment = 7;
    displayOneSegment(0, segment);
    printf("Pot=%3d segment=%d\n", code, segment);
    fflush(stdout);
    delay(180);
  }
  return 0;
}
