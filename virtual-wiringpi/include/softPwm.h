/*
 * softPwm.h - software PWM for the virtual wiringPi library
 *
 * API-compatible with wiringPi's softPwm.h.
 * Copyright (c) 2012 Gordon Henderson. LGPL-3.0-or-later.
 */

#ifndef __SOFT_PWM_H__
#define __SOFT_PWM_H__

#ifdef __cplusplus
extern "C" {
#endif

extern int softPwmCreate(int pin, int initialValue, int pwmRange);
extern void softPwmWrite(int pin, int value);
extern void softPwmStop(int pin);

#ifdef __cplusplus
}
#endif

#endif
