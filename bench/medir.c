// medir: arranca un lanzador y mide ms hasta que aparece su ventana, memoria y CPU.
// Uso: medir <ms_abierto> <cmd> [args...]  -> imprime: map_ms rss_kb hwm_kb cpu_ms_arranque cpu_ms_quieto hilos hijos
#define _GNU_SOURCE
#include <X11/Xlib.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <signal.h>
#include <time.h>
#include <unistd.h>
#include <sys/wait.h>
#include <poll.h>
#include <dirent.h>

static double ahora(void){struct timespec t;clock_gettime(CLOCK_MONOTONIC,&t);return t.tv_sec*1e3+t.tv_nsec/1e6;}
static long tck;
static double cpu_ms(pid_t p){ // utime+stime del proceso y sus hilos
  char f[64],b[1024];snprintf(f,64,"/proc/%d/stat",p);FILE*x=fopen(f,"r");if(!x)return -1;
  if(!fgets(b,sizeof b,x)){fclose(x);return -1;}fclose(x);
  char*s=strrchr(b,')');unsigned long u,st;sscanf(s+2,"%*c %*d %*d %*d %*d %*d %*u %*u %*u %*u %*u %lu %lu",&u,&st);
  return (u+st)*1000.0/tck;}
static long campo(pid_t p,const char*k){char f[64],l[256];snprintf(f,64,"/proc/%d/status",p);FILE*x=fopen(f,"r");long v=-1;
  if(!x)return -1;while(fgets(l,256,x))if(!strncmp(l,k,strlen(k))){v=atol(l+strlen(k)+1);break;}fclose(x);return v;}
static int hijos(pid_t p){ // descendientes directos
  int n=0;DIR*d=opendir("/proc");struct dirent*e;char f[300],b[512];
  while((e=readdir(d))){if(e->d_name[0]<'0'||e->d_name[0]>'9')continue;snprintf(f,300,"/proc/%s/stat",e->d_name);
    FILE*x=fopen(f,"r");if(!x)continue;if(fgets(b,512,x)){char*s=strrchr(b,')');int pp;sscanf(s+2,"%*c %d",&pp);if(pp==p)n++;}fclose(x);}
  closedir(d);return n;}
// Suma RSS de proceso + hijos directos
static long rss_total(pid_t p){long t=campo(p,"VmRSS");DIR*d=opendir("/proc");struct dirent*e;char f[300],b[512];
  while((e=readdir(d))){if(e->d_name[0]<'0'||e->d_name[0]>'9')continue;snprintf(f,300,"/proc/%s/stat",e->d_name);
    FILE*x=fopen(f,"r");if(!x)continue;if(fgets(b,512,x)){char*s=strrchr(b,')');int pp;sscanf(s+2,"%*c %d",&pp);if(pp==p)t+=campo(atoi(e->d_name),"VmRSS");}fclose(x);}
  closedir(d);return t;}

int main(int c,char**v){
  if(c<3){fprintf(stderr,"uso: medir <ms_abierto> <cmd>...\n");return 2;}
  tck=sysconf(_SC_CLK_TCK);int abierto=atoi(v[1]);
  Display*d=XOpenDisplay(NULL);if(!d){fprintf(stderr,"sin X\n");return 1;}
  Window r=DefaultRootWindow(d);XSelectInput(d,r,SubstructureNotifyMask);XSync(d,True);
  double t0=ahora();pid_t p=fork();
  if(!p){setsid();if(!freopen("/dev/null","w",stdout))_exit(126);execvp(v[2],v+2);_exit(127);}
  int fd=ConnectionNumber(d);double tmap=-1;
  while(ahora()-t0<5000){
    while(XPending(d)){XEvent e;XNextEvent(d,&e);if(e.type==MapNotify&&tmap<0)tmap=ahora()-t0;}
    if(tmap>=0)break;
    int st;if(waitpid(p,&st,WNOHANG)==p){fprintf(stderr,"salió antes de mostrar ventana (%d)\n",WEXITSTATUS(st));return 1;}
    struct pollfd q={fd,POLLIN,0};poll(&q,1,1);}
  usleep(300000); // deja que pinte y cargue iconos
  double ca=cpu_ms(p);long rss=rss_total(p),hwm=campo(p,"VmHWM"),hil=campo(p,"Threads");int h=hijos(p);
  double cq=0;if(abierto>300){usleep((abierto-300)*1000);cq=(cpu_ms(p)-ca)*1000.0/(abierto-300);} // ms CPU por segundo abierto
  kill(-p,SIGTERM);usleep(100000);kill(-p,SIGKILL);waitpid(p,NULL,0);
  printf("%.1f %ld %ld %.0f %.1f %ld %d\n",tmap,rss,hwm,ca,cq,hil,h);return tmap<0;}
