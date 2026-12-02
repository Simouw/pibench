/*
 * wiringPi.h - virtual Raspberry Pi GPIO library for PiBench
 *
 * API-compatible with wiringPi 3.x (https://github.com/WiringPi/WiringPi),
 * which is Copyright (c) 2012-2019 Gordon Henderson and contributors,
 * licensed under the GNU Lesser General Public License v3 or later.
 *
 * This virtual implementation intercepts every GPIO operation and forwards it
 * over a Unix domain socket to the PiBench simulation engine.  It NEVER touches
 * the host's GPIO devices, /dev/gpiomem, /dev/mem or sysfs GPIO.
 *
 * It is intended to be linked instead of the real wiringPi when building a
 * student program inside the PiBench laboratory.  Programs built against it can
 * be moved unchanged to a physical Raspberry Pi and linked against the real
 * wiringPi library.
 *
 * This file is part of PiBench and is distributed under the GNU GPL v3 or later.
 */

#ifndef __WIRING_PI_H__
#define __WIRING_PI_H__

#include <stdbool.h>

#ifndef TRUE
#define TRUE true
#endif
#ifndef FALSE
#define FALSE false
#endif

#define UNU __attribute__((unused))

#define PI_GPIO_MASK (0xFFFFFFC0)

/* wiringPi numbering modes */
enum WPI_MODE {
  WPI_MODE_PINS = 0,
  WPI_MODE_GPIO = 1,
  WPI_MODE_GPIO_SYS = 2,
  WPI_MODE_PHYS = 3,
  WPI_MODE_PIFACE = 4,
  WPI_MODE_GPIO_DEVICE_BCM = 5,
  WPI_MODE_GPIO_DEVICE_WPI = 6,
  WPI_MODE_GPIO_DEVICE_PHYS = 7,
  WPI_MODE_UNINITIALISED = -1,
};

/* pin modes */
enum WPI_PIN_MODE {
  INPUT = 0,
  OUTPUT = 1,
  PWM_OUTPUT = 2,
  PWM_MS_OUTPUT = 8,
  PWM_BAL_OUTPUT = 9,
  GPIO_CLOCK = 3,
  SOFT_PWM_OUTPUT = 4,
  SOFT_TONE_OUTPUT = 5,
  PWM_TONE_OUTPUT = 6,
  PM_OFF = 7
};

enum WPI_PIN_LEVEL { LOW = 0, HIGH = 1 };

enum WPI_PUD_MODE { PUD_OFF = 0, PUD_DOWN = 1, PUD_UP = 2 };

enum WPI_PWM_MODE { PWM_MODE_MS = 0, PWM_MODE_BAL = 1 };

enum WPI_INTERRUPT_LEVEL {
  INT_EDGE_SETUP = 0,
  INT_EDGE_FALLING = 1,
  INT_EDGE_RISING = 2,
  INT_EDGE_BOTH = 3
};

enum PI_MODEL {
  PI_MODEL_A = 0,
  PI_MODEL_B = 1,
  PI_MODEL_AP = 2,
  PI_MODEL_BP = 3,
  PI_MODEL_2 = 4,
  PI_ALPHA = 5,
  PI_MODEL_CM = 6,
  PI_MODEL_3B = 8,
  PI_MODEL_ZERO = 9,
  PI_MODEL_CM3 = 10,
  PI_MODEL_ZERO_W = 12,
  PI_MODEL_3BP = 13,
  PI_MODEL_3AP = 14,
  PI_MODEL_CM3P = 16,
  PI_MODEL_4B = 17,
  PI_MODEL_ZERO_2W = 18,
  PI_MODEL_400 = 19,
  PI_MODEL_CM4 = 20,
  PI_MODEL_5 = 23,
  PI_MODEL_CM5 = 24,
  PI_MODEL_500 = 25,
  PI_MODEL_UNKNOWN = 99
};

enum WPI_PIN_TYPE {
  WPI_PIN_BCM = 0,
  WPI_PIN_WPI = 1,
  WPI_PIN_PHYS = 2
};

#ifdef __cplusplus
extern "C" {
#endif

/* Setup */
extern int wiringPiSetup(void);
extern int wiringPiSetupGpio(void);
extern int wiringPiSetupPhys(void);
extern int wiringPiSetupSys(void);
extern int wiringPiSetupPinType(enum WPI_PIN_TYPE pinType);

/* GPIO */
extern void pinMode(int pin, int mode);
extern void pullUpDnControl(int pin, int pud);
extern int digitalRead(int pin);
extern void digitalWrite(int pin, int value);
extern void pwmWrite(int pin, int value);
extern void pwmSetMode(int mode);
extern void pwmSetRange(unsigned int range);
extern void pwmSetClock(int divisor);
extern void pwmToneWrite(int pin, int freq);
extern void pinModeAlt(int pin, int mode);
extern int getAlt(int pin);
extern void setPadDrive(int group, int value);
extern void digitalWriteByte(int value);
extern unsigned int digitalReadByte(void);
extern int analogRead(int pin);
extern void analogWrite(int pin, int value);

/* Interrupts */
struct WPIWfiStatus {
  int statusOK;
  unsigned int pinBCM;
  int edge;
  long long int timeStamp_us;
};
extern int wiringPiISR(int pin, int mode, void (*function)(void));
extern int wiringPiISRStop(int pin);
extern int wiringPiISR2(int pin, int edgeMode,
                        void (*function)(struct WPIWfiStatus wfiStatus,
                                        void *userdata),
                        unsigned long debounce_period_us, void *userdata);

/* Timing */
extern void delay(unsigned int ms);
extern void delayMicroseconds(unsigned int us);
extern void delayMicrosecondsHard(unsigned int us);

/* bit-banged shift helpers, as in wiringPi 2.x/3.x */
#define LSBFIRST 0
#define MSBFIRST 1
extern void shiftOut(int dPin, int cPin, int order, int val);
extern unsigned char shiftIn(int dPin, int cPin, int order);
extern unsigned int millis(void);
extern unsigned int micros(void);
extern unsigned long long piMicros64(void);

/* Board information */
extern int piGpioLayout(void);
extern int piBoardRev(void);
extern void piBoardId(int *model, int *rev, int *mem, int *maker, int *overVolted);
extern int piBoard40Pin(void);
extern int piRP1Model(void);
extern int wpiPinToGpio(int wpiPin);
extern int physPinToGpio(int physPin);

/* Threads / misc */
extern int piHiPri(const int pri);
extern int piThreadCreate(void *(*fn)(void *));
extern void piLock(int key);
extern void piUnlock(int key);
extern int wiringPiGpioDeviceGetFd(void);

#ifdef __cplusplus
}
#endif

#endif /* __WIRING_PI_H__ */
