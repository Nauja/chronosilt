// Chrono Silt reference port and baselines. usage: sim key=value ...
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>
#include <stdint.h>
enum{SILT,VICSEK,CHIRAL,PHYS};
static int model=SILT,N=350,G=90,seed=1,L=1,ts=0,snap=0,dump=0,scr=0;static double T=200,W=.55,A=4.5,LAM=.988,ETA=.35,SIG=.15,V=.28,DT=.016,LOOK=.018,R=.06,TS=100;
static uint64_t s[2];static uint64_t nx(uint64_t*q){uint64_t a=q[0],b=q[1];q[0]=b;a^=a<<23;q[1]=a^b^(a>>17)^(b>>26);return q[1]+b;}
static double U(uint64_t*q){return (nx(q)>>11)*0x1p-53;}
static double gs(uint64_t*q){double u=U(q);if(u<1e-300)u=1e-300;return sqrt(-2*log(u))*cos(2*M_PI*U(q));}
static double wrap(double v,double m){return fmod(fmod(v,m)+m,m);}
static double *x,*y,*p;static float *f,*ds,*tr,*tr2;static int *dc,*tc;static int C;
static double samp(float*F,double px,double py){int i=(int)wrap(floor(px/L*C),C),j=(int)wrap(floor(py/L*C),C);return F[j*C+i];}
static void step(uint64_t*q){double ns=SIG*sqrt(DT),cap=.4*G*V;int nt=0;
 static double*np;if(!np)np=malloc(N*sizeof*np);
 if(model==VICSEK||model==CHIRAL){for(int i=0;i<N;i++){double a=0,b=0;int n=0;for(int j=0;j<N;j++){double dx=fabs(x[i]-x[j]),dy=fabs(y[i]-y[j]);if(dx>L*.5)dx=L-dx;if(dy>L*.5)dy=L-dy;if(dx*dx+dy*dy<R*R){a+=cos(p[j]);b+=sin(p[j]);n++;}}
   a/=n;b/=n;double hx=cos(p[i]),hy=sin(p[i]),m=hypot(a,b),t=A*m*atan2(hx*b-hy*a,hx*a+hy*b);if(t>cap)t=cap;if(t<-cap)t=-cap;np[i]=p[i]+(t+(model==CHIRAL?W:0))*DT+ns*gs(q);}
  for(int i=0;i<N;i++){p[i]=np[i];x[i]=wrap(x[i]+V*cos(p[i])*DT,L);y[i]=wrap(y[i]+V*sin(p[i])*DT,L);}return;}
 if(model==PHYS){double SO=9./G,SA=M_PI/8,RA=M_PI/4;for(int i=0;i<N;i++){double c=samp(tr,x[i]+SO*cos(p[i]),y[i]+SO*sin(p[i])),l=samp(tr,x[i]+SO*cos(p[i]-SA),y[i]+SO*sin(p[i]-SA)),r=samp(tr,x[i]+SO*cos(p[i]+SA),y[i]+SO*sin(p[i]+SA));
   if(c>l&&c>r);else if(c<l&&c<r)p[i]+=U(q)<.5?RA:-RA;else if(l<r)p[i]+=RA;else if(r<l)p[i]-=RA;p[i]+=ns*gs(q);
   x[i]=wrap(x[i]+V*cos(p[i])*DT,L);y[i]=wrap(y[i]+V*sin(p[i])*DT,L);}
  for(int i=0;i<N;i++)tr[(int)(y[i]/L*C)*C+(int)(x[i]/L*C)]+=5;
  for(int j=0;j<C;j++)for(int i=0;i<C;i++){float z=0;for(int b=-1;b<2;b++)for(int a=-1;a<2;a++)z+=tr[((j+b+C)%C)*C+(i+a+C)%C];tr2[j*C+i]=z/9*.9f;}float*t=tr;tr=tr2;tr2=t;return;}
 for(int i=0;i<N;i++){double hx=cos(p[i]),hy=sin(p[i]),px=wrap(x[i]+LOOK*hx,L),py=wrap(y[i]+LOOK*hy,L),gx=px/L*C-.5,gy=py/L*C-.5,x0=floor(gx),y0=floor(gy),fx=gx-x0,fy=gy-y0;
  int a=((int)x0+C)%C,b=(a+1)%C,c=((int)y0+C)%C,d=(c+1)%C;int k0=(c*C+a)*2,k1=(c*C+b)*2,k2=(d*C+a)*2,k3=(d*C+b)*2;double w0=(1-fx)*(1-fy),w1=fx*(1-fy),w2=(1-fx)*fy,w3=fx*fy;
  double sx=f[k0]*w0+f[k1]*w1+f[k2]*w2+f[k3]*w3,sy=f[k0+1]*w0+f[k1+1]*w1+f[k2+1]*w2+f[k3+1]*w3,m=hypot(sx,sy),n=SIG>0?gs(q)*ns:0;
  if(m>1e-4){double t=A*m*atan2(hx*sy-hy*sx,hx*sx+hy*sy);if(t>cap)t=cap;if(t<-cap)t=-cap;p[i]+=t*DT+n;}else p[i]+=n;
  p[i]=atan2(sin(p[i]),cos(p[i]));double nhx=cos(p[i]),nhy=sin(p[i]);x[i]=wrap(x[i]+V*nhx*DT,L);y[i]=wrap(y[i]+V*nhy*DT,L);
  int k=(int)(y[i]/L*C)*C+(int)(x[i]/L*C);if(dc[k]++==0)tc[nt++]=k;ds[k*2]+=nhx;ds[k*2+1]+=nhy;}
 for(int t=0;t<nt;t++){int c=tc[t],k=c*2,n=dc[c];double r=1-pow(1-ETA,n);f[k]+=r*(ds[k]/n-f[k]);f[k+1]+=r*(ds[k+1]/n-f[k+1]);double m=hypot(f[k],f[k+1]);if(m>1){f[k]/=m;f[k+1]/=m;}ds[k]=ds[k+1]=0;dc[c]=0;}
 double co=cos(W*DT),si=sin(W*DT);for(int k=0;k<C*C*2;k+=2){double a=f[k],b=f[k+1],rx=LAM*(a*co-b*si),ry=LAM*(a*si+b*co);if(rx*rx+ry*ry<1e-6)f[k]=f[k+1]=0;else{f[k]=rx;f[k+1]=ry;}}}
static int defects(void){int B=5,D=C/B;double*t=malloc(D*D*sizeof*t);for(int j=0;j<D;j++)for(int i=0;i<D;i++){double a=0,b=0;for(int v=0;v<B;v++)for(int u=0;u<B;u++){int k=((j*B+v)*C+i*B+u)*2;a+=f[k];b+=f[k+1];}t[j*D+i]=atan2(b,a);}
 int n=0;for(int j=0;j<D;j++)for(int i=0;i<D;i++){int e=(i+1)%D,g=(j+1)%D;double q[5]={t[j*D+i],t[j*D+e],t[g*D+e],t[g*D+i],t[j*D+i]},z=0;for(int k=0;k<4;k++)z+=remainder(q[k+1]-q[k],2*M_PI);if(fabs(z)>3)n++;}free(t);return n;}
static double localorder(double*fano){int B=10*L;static double a[1600],b[1600];static int n[1600];memset(a,0,sizeof a);memset(b,0,sizeof b);memset(n,0,sizeof n);for(int i=0;i<N;i++){int k=(int)(y[i]/L*B)*B+(int)(x[i]/L*B);a[k]+=cos(p[i]);b[k]+=sin(p[i]);n[k]++;}
 double s=0,v=0,mu=(double)N/(B*B);int c=0;for(int k=0;k<B*B;k++){if(n[k]>1){s+=(hypot(a[k],b[k])*hypot(a[k],b[k])-n[k])/(n[k]*(n[k]-1.));c++;}v+=(n[k]-mu)*(n[k]-mu);}*fano=v/(B*B)/mu;return c?s/c:0;}
static void img(const char*fn){FILE*o=fopen(fn,"wb");fwrite(&C,4,1,o);fwrite(&N,4,1,o);if(model==PHYS)for(int k=0;k<C*C;k++){float z[2]={tr[k],0};fwrite(z,4,2,o);}else fwrite(f,4,C*C*2,o);for(int i=0;i<N;i++){float z[3]={x[i]/L,y[i]/L,p[i]};fwrite(z,4,3,o);}fclose(o);}
int main(int c,char**v){const char*tag="";for(int i=1;i<c;i++){char*e=strchr(v[i],'=');*e=0;double z=atof(e+1);char*k=v[i];
#define K(n,q) if(!strcmp(k,n))q=z;
 K("model",model)K("G",G)K("v",V)K("N",N)K("seed",seed)K("L",L)K("T",T)K("w",W)K("a",A)K("lam",LAM)K("eta",ETA)K("sig",SIG)K("ts",ts)K("snap",snap)K("dump",dump)K("scr",scr)K("TS",TS)if(!strcmp(k,"tag"))tag=e+1;}
 C=G*L;N*=L*L;s[0]=seed*0x9E3779B97F4A7C15ull+1;s[1]=seed*0xD1B54A32D192ED03ull+7;for(int i=0;i<20;i++)nx(s);uint64_t s2[2]={s[0]^99,s[1]^12345};
 x=calloc(N,8);y=calloc(N,8);p=calloc(N,8);f=calloc(C*C*2,4);ds=calloc(C*C*2,4);dc=calloc(C*C,4);tc=calloc(N,4);tr=calloc(C*C,4);tr2=calloc(C*C,4);
 for(int i=0;i<N;i++){x[i]=U(s)*L;y[i]=U(s)*L;p[i]=U(s)*2*M_PI;}
 if(dump){printf("{\"init\":[");for(int i=0;i<N;i++)printf("%s[%.17g,%.17g,%.17g]",i?",":"",x[i],y[i],p[i]);printf("],\"end\":[");for(int i=0;i<dump;i++)step(s);for(int i=0;i<N;i++)printf("%s[%.17g,%.17g,%.17g]",i?",":"",x[i],y[i],p[i]);printf("]}\n");return 0;}
 int n=(int)(T/DT+.5),h=n/2,cn=0;double ph=0,Q=0,lo=0,fa=0,un=0,la=0,ar=0;
 for(int k=0;k<n;k++){if(scr&&k==(int)(TS/DT))for(int i=0;i<N;i++)p[i]=U(s2)*2*M_PI;step(s);double t=(k+1)*DT;
  double a=0,b=0,a2=0,b2=0;for(int i=0;i<N;i++){double cc=cos(p[i]),ss=sin(p[i]);a+=cc;b+=ss;a2+=cc*cc-ss*ss;b2+=2*cc*ss;}a/=N;b/=N;ar=atan2(b,a);
  if(k>=h){if(k>h)un+=remainder(ar-la,2*M_PI);ph+=hypot(a,b);Q+=hypot(a2,b2)/N;if(k%25==0){double z;lo+=localorder(&z);fa+=z;cn++;}}la=ar;
  if(ts&&(k+1)%ts==0){double z;localorder(&z);printf("%s %d %.3f %.4f %.4f %d\n",tag,seed,t,hypot(a,b),ar,model==SILT?defects():0);}
  if(snap&&(k+1==63||k+1==625||k+1==2500||k+1==n)){char fn[99];sprintf(fn,"snap_%s_%d.bin",tag,k+1);img(fn);}}
 if(!ts)printf("%s model=%d seed=%d L=%d w=%g a=%g lam=%g sig=%g phi=%.4f Q=%.4f local=%.4f fano=%.3f Omega=%.4f arg=%.4f\n",tag,model,seed,L,W,A,LAM,SIG,ph/(n-h),Q/(n-h),lo/cn,fa/cn,un/((n-h-1)*DT),ar);}
