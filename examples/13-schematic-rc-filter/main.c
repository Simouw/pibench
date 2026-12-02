#include <wiringPi.h>
int main(void) { wiringPiSetup(); pinMode(2, INPUT); for (;;) delay(1000); }
