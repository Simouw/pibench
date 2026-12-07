#include <wiringPi.h>
#include <stdio.h>
#define LED1 0
#define LED2 2
#define LED3 3
#define BUTTON 4
#define BUZZER 5
int main(void){
  wiringPiSetup();
  pinMode(LED1,OUTPUT);pinMode(LED2,OUTPUT);pinMode(LED3,OUTPUT);
  pinMode(BUTTON,INPUT);pullUpDnControl(BUTTON,PUD_UP);
  pinMode(BUZZER,OUTPUT);
  int count=0,last=1;
  for(int loop=0;loop<400;loop++){
    int now=digitalRead(BUTTON);
    if(last==1 && now==0){ count=(count+1)%4; if(count==0){digitalWrite(LED1,LOW);digitalWrite(LED2,LOW);digitalWrite(LED3,LOW);} if(count>=1)digitalWrite(LED1,HIGH); if(count>=2)digitalWrite(LED2,HIGH); if(count>=3)digitalWrite(LED3,HIGH); printf("count=%d\n",count);fflush(stdout); }
    last=now;
    if(count==3){digitalWrite(BUZZER,(loop/5)%2);}else digitalWrite(BUZZER,LOW);
    delay(250);
  }
  digitalWrite(LED1,LOW);digitalWrite(LED2,LOW);digitalWrite(LED3,LOW);digitalWrite(BUZZER,LOW);
  return 0;
}