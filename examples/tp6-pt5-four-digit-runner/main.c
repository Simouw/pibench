/*
 * TP6 pt 5 - Reactive runner extended to four digits
 *
 * Same pin adaptation as pt 4.  ADC code 0..255 maps to 32 border positions:
 * position = code * 32 / 256, digit = position / 8, segment = position % 8.
 * The supplied PDF does not contain the original sequence figure; this
 * traversal is documented and consistent.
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
    int position = (code * 32) / 256;
    if (position > 31) position = 31;
    int digit = position / 8;
    int segment = position % 8;
    displayOneSegment(digit, segment);
    printf("Pot=%3d position=%2d digit=%d segment=%d\n", code, position, digit, segment);
    fflush(stdout);
    delay(180);
  }
  return 0;
}
