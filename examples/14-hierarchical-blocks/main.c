/*
 * Nested hierarchical blocks: a divide-by-4 counter built from two
 * divide-by-2 blocks, each containing a D latch with inverted feedback.
 *
 * Open the DIV block in the block editor to edit the definition; every
 * instance shares the definition but keeps independent runtime state.
 */
#include <wiringPi.h>
#include <stdio.h>
int main(void) {
  wiringPiSetup();
  pinMode(0, OUTPUT);  /* clock -> DIV.CLK */
  for (int i = 0; i < 200; i++) {
    digitalWrite(0, i & 1);
    printf("clock %d\n", i & 1);
    fflush(stdout);
    delay(100);
  }
  return 0;
}
