/*
 * TP I2C-E: multithreaded distance + temperature monitor with HOLD.
 *
 * Threads:
 *   - HC-SR04 distance acquisition (GPIO trigger/echo timing)
 *   - DS18B20 acquisition through the Linux-style virtual w1 filesystem
 * Main thread:
 *   - formats both values on a PCF8574-backed LCD1602
 *   - toggles HOLD on a real GPIO interrupt (press the virtual button)
 *
 * The temperature file is /sys/bus/w1/devices/28-.../w1_slave inside the
 * sandbox; PiBench exposes it as a read-only virtual tree.  No host /sys or
 * physical GPIO is touched.
 */
#include <wiringPi.h>
#include <wiringPiI2C.h>
#include <dirent.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

#define TRIG 0   /* wPi 0 = BCM 17 = physical 11 */
#define ECHO 2   /* wPi 2 = BCM 27 = physical 13 */
#define BTN  3   /* wPi 3 = BCM 22 = physical 15 */
#define LCD_ADDR 0x27

static int lcd;
static int lcd_errors;
static unsigned lcd_ops;
static char w1_path[512];
static pthread_mutex_t data_lock = PTHREAD_MUTEX_INITIALIZER;
static float g_distance_cm;
static float g_temperature_c;
static int g_distance_ok;
static int g_temperature_ok;
static atomic_int g_hold;
static atomic_int g_stop;

/* ---------------------------------------------------------- LCD1602 I2C */
static void lcd_nibble(int nibble, int rs) {
  int base = 0x08 | (rs ? 0x01 : 0x00);
  if (wiringPiI2CWrite(lcd, base | ((nibble & 0x0F) << 4) | 0x04) < 0) lcd_errors++;
  if (wiringPiI2CWrite(lcd, base | ((nibble & 0x0F) << 4)) < 0) lcd_errors++;
  lcd_ops++;
}

static void lcd_cmd(int c) {
  lcd_nibble((c >> 4) & 0x0F, 0);
  lcd_nibble(c & 0x0F, 0);
}

static void lcd_data(int c) {
  lcd_nibble((c >> 4) & 0x0F, 1);
  lcd_nibble(c & 0x0F, 1);
}

static void lcd_init(void) {
  delay(50);
  lcd_nibble(0x03, 0);
  delay(5);
  lcd_nibble(0x03, 0);
  delay(5);
  lcd_nibble(0x03, 0);
  delay(2);
  lcd_nibble(0x02, 0);
  lcd_cmd(0x28); /* 4-bit, 2 lines */
  lcd_cmd(0x0C); /* display on, cursor off */
  lcd_cmd(0x06); /* increment */
  lcd_cmd(0x01); /* clear */
  delay(2);
}

static void lcd_line(int row, const char *text) {
  lcd_cmd(0x80 | (row ? 0x40 : 0x00));
  for (int i = 0; i < 16; i++) lcd_data(i < (int)strlen(text) ? text[i] : ' ');
}

/* ------------------------------------------------------------ 1-Wire FS */
static int find_w1_device(void) {
  DIR *dir = opendir("/sys/bus/w1/devices");
  if (!dir) return 0;
  struct dirent *e;
  int found = 0;
  while ((e = readdir(dir)) != NULL) {
    if (strncmp(e->d_name, "28-", 3) != 0) continue;
    snprintf(w1_path, sizeof w1_path,
             "/sys/bus/w1/devices/%s/w1_slave", e->d_name);
    found = 1;
    break;
  }
  closedir(dir);
  return found;
}

static int read_temperature(float *out) {
  char line[256] = {0};
  if (!w1_path[0] && !find_w1_device()) return 0;
  FILE *f = fopen(w1_path, "r");
  if (!f) return 0;
  int ok = 0;
  if (fgets(line, sizeof line, f) && strstr(line, "YES")) {
    if (fgets(line, sizeof line, f)) {
      char *t = strstr(line, "t=");
      if (t) {
        *out = atoi(t + 2) / 1000.0f;
        ok = 1;
      }
    }
  }
  fclose(f);
  return ok;
}

/* ----------------------------------------------------------- HC-SR04 */
static int read_distance(float *cm) {
  digitalWrite(TRIG, LOW);
  delayMicroseconds(2);
  digitalWrite(TRIG, HIGH);
  delayMicroseconds(10);
  digitalWrite(TRIG, LOW);

  unsigned long t0 = micros();
  while (digitalRead(ECHO) == 0) {
    if (micros() - t0 > 40000UL) return 0;
  }
  t0 = micros();
  while (digitalRead(ECHO) == 1) {
    if (micros() - t0 > 40000UL) return 0;
  }
  unsigned long width = micros() - t0;
  if (width < 20) return 0;
  *cm = width / 58.0f;
  return 1;
}

static void *distance_thread(void *arg) {
  (void)arg;
  while (!atomic_load(&g_stop)) {
    if (!atomic_load(&g_hold)) {
      float cm = 0;
      int ok = read_distance(&cm);
      pthread_mutex_lock(&data_lock);
      g_distance_ok = ok;
      if (ok) g_distance_cm = cm;
      pthread_mutex_unlock(&data_lock);
    }
    usleep(120000);
  }
  return NULL;
}

static void *temperature_thread(void *arg) {
  (void)arg;
  while (!atomic_load(&g_stop)) {
    if (!atomic_load(&g_hold)) {
      float c = 0;
      int ok = read_temperature(&c);
      pthread_mutex_lock(&data_lock);
      g_temperature_ok = ok;
      if (ok) g_temperature_c = c;
      pthread_mutex_unlock(&data_lock);
    }
    usleep(250000);
  }
  return NULL;
}

/* ------------------------------------------------------------- button */
static void on_button(struct WPIWfiStatus status, void *userdata) {
  (void)status;
  (void)userdata;
  atomic_store(&g_hold, !atomic_load(&g_hold));
}

int main(void) {
  if (wiringPiSetup() == -1) return 1;
  pinMode(TRIG, OUTPUT);
  pinMode(ECHO, INPUT);
  pinMode(BTN, INPUT);
  pullUpDnControl(BTN, PUD_UP);
  lcd = wiringPiI2CSetup(LCD_ADDR);
  if (lcd < 0) {
    printf("LCD1602 not found at 0x%02X\n", LCD_ADDR);
    return 2;
  }
  lcd_init();
  find_w1_device();
  if (wiringPiISR2(BTN, INT_EDGE_FALLING, on_button, 120000, NULL) < 0) {
    printf("cannot register button interrupt\n");
    return 3;
  }

  pthread_t td, tt;
  pthread_create(&td, NULL, distance_thread, NULL);
  pthread_create(&tt, NULL, temperature_thread, NULL);

  for (int cycle = 0; cycle < 80; cycle++) {
    char line0[32], line1[32];
    pthread_mutex_lock(&data_lock);
    int dok = g_distance_ok;
    int tok = g_temperature_ok;
    float d = g_distance_cm;
    float c = g_temperature_c;
    pthread_mutex_unlock(&data_lock);

    if (atomic_load(&g_hold)) {
      snprintf(line0, sizeof line0, "HOLD");
      snprintf(line1, sizeof line1, "press to resume");
      lcd_line(0, line0);
      lcd_line(1, line1);
      printf("HOLD\n");
    } else {
      snprintf(line0, sizeof line0, "DIST %6.1f cm", dok ? d : 0.0f);
      snprintf(line1, sizeof line1, "TEMP %6.2f C", tok ? c : 0.0f);
      lcd_line(0, line0);
      lcd_line(1, line1);
      printf("dist=%s(%.1f) temp=%s(%.2f) lcd_ops=%u err=%d\n", dok ? "ok" : "missing", d, tok ? "ok" : "missing", c, lcd_ops, lcd_errors);
    }
    fflush(stdout);
    delay(250);
  }

  atomic_store(&g_stop, 1);
  pthread_join(td, NULL);
  pthread_join(tt, NULL);
  lcd_cmd(0x01);
  printf("monitor stopped\n");
  return 0;
}
