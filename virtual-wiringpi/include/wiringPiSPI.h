/*
 * Minimal wiringPiSPI.h for the PiBench virtual laboratory (unsupported in V0).
 */
#ifndef __WIRING_PI_SPI_H__
#define __WIRING_PI_SPI_H__

#ifdef __cplusplus
extern "C" {
#endif

extern int wiringPiSPISetup(int channel, int speed);
extern int wiringPiSPISetupMode(int channel, int speed, int mode);
extern int wiringPiSPIDataRW(int channel, unsigned char *data, int len);

#ifdef __cplusplus
}
#endif

#endif
