#include <wiringPi.h>
#include <wiringPiSPI.h>
#include <stdio.h>

int main(void) {
  if (wiringPiSetup() == -1) return 1;
  if (wiringPiSPISetup(0, 1000000) < 0) { printf("SPI setup failed\n"); return 2; }
  for (int i = 0; i < 20; i++) {
    unsigned char buf[3] = {1, 0x80, 0};   /* start bit, channel 0, single ended */
    wiringPiSPIDataRW(0, buf, 3);
    int code = ((buf[1] & 3) << 8) | buf[2];
    printf("ADC %4d  %.3f V\n", code, code * 3.3 / 1023.0);
    fflush(stdout);
    delay(250);
  }
  return 0;
}
