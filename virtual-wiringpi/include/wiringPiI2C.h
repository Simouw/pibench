/*
 * Minimal wiringPiI2C.h for the PiBench virtual laboratory.
 * The I2C subsystem is not simulated in V0; calls produce runtime diagnostics.
 */
#ifndef __WIRING_PI_I2C_H__
#define __WIRING_PI_I2C_H__

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

extern int wiringPiI2CSetup(int devId);
extern int wiringPiI2CRead(int fd);
extern int wiringPiI2CWrite(int fd, int data);
extern int wiringPiI2CWriteReg8(int fd, int reg, int value);
extern int wiringPiI2CWriteReg16(int fd, int reg, int value);
extern int wiringPiI2CReadReg8(int fd, int reg);
extern int wiringPiI2CReadReg16(int fd, int reg);

#ifdef __cplusplus
}
#endif

#endif
