/*
 * TP6 pt 2 - ADC acquisition with the ADC0832 and slide potentiometer
 *
 * Wiring (WiringPi numbering, from the assignment sample):
 *   ADC_CS  = 0 (physical 11)
 *   ADC_DIO = 1 (physical 12, shared command/data)
 *   ADC_CLK = 2 (physical 13)
 *   CH0     = potentiometer wiper
 *   VCC/GND = 3.3 V / GND
 */
#include <wiringPi.h>
#include <stdio.h>

typedef unsigned char uchar;

#define ADC_CS  0
#define ADC_DIO 1
#define ADC_CLK 2

static uchar get_ADC_Result(void) {
  uchar i;
  uchar dat1 = 0, dat2 = 0;

  digitalWrite(ADC_CS, 0); /* select */

  digitalWrite(ADC_CLK, 0);
  digitalWrite(ADC_DIO, 1); delayMicroseconds(2);
  digitalWrite(ADC_CLK, 1); delayMicroseconds(2);
  digitalWrite(ADC_CLK, 0);

  digitalWrite(ADC_DIO, 1); delayMicroseconds(2); /* single-ended */
  digitalWrite(ADC_CLK, 1); delayMicroseconds(2);
  digitalWrite(ADC_CLK, 0);

  digitalWrite(ADC_DIO, 0); delayMicroseconds(2); /* CH0 */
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

  digitalWrite(ADC_CS, 1); /* deselect */
  pinMode(ADC_DIO, OUTPUT);
  return (dat1 == dat2) ? dat1 : 0;
}

int main(void) {
  if (wiringPiSetup() == -1) return 1;
  pinMode(ADC_CS, OUTPUT);
  pinMode(ADC_CLK, OUTPUT);
  pinMode(ADC_DIO, OUTPUT);
  for (int i = 0; i < 40; i++) {
    pinMode(ADC_DIO, OUTPUT);
    uchar result = get_ADC_Result();
    printf("ADC result = %3u   voltage = %.3f V\n", result, result * 3.3 / 255.0);
    fflush(stdout);
    delay(250);
  }
  return 0;
}
