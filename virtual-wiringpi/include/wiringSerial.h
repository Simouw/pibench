/*
 * Minimal wiringSerial.h for the PiBench virtual laboratory (unsupported in V0).
 */
#ifndef __WIRING_PI_SERIAL_H__
#define __WIRING_PI_SERIAL_H__

#ifdef __cplusplus
extern "C" {
#endif

extern int serialOpen(const char *device, int baud);
extern void serialClose(int fd);
extern void serialPutchar(int fd, unsigned char c);
extern void serialPuts(int fd, const char *s);
extern void serialPrintf(int fd, const char *fmt, ...);
extern int serialDataAvail(int fd);
extern int serialGetchar(int fd);

#ifdef __cplusplus
}
#endif

#endif
