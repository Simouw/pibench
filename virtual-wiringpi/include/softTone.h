/*
 * Minimal softTone.h for the PiBench virtual laboratory (unsupported in V0).
 */
#ifndef __SOFT_TONE_H__
#define __SOFT_TONE_H__

#ifdef __cplusplus
extern "C" {
#endif

extern int softToneCreate(int pin);
extern void softToneWrite(int pin, int freq);
extern void softToneStop(int pin);

#ifdef __cplusplus
}
#endif

#endif
