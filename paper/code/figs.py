import struct,zlib,math,sys,colorsys,collections as c
from an import theory,ms
P=sys.argv[1]
def png(fn,w,h,px):
    raw=b''.join(b'\0'+bytes(px[y*w*3:(y+1)*w*3]) for y in range(h))
    k=lambda t,d:struct.pack('>I',len(d))+t+d+struct.pack('>I',zlib.crc32(t+d))
    open(fn,'wb').write(b'\x89PNG\r\n\x1a\n'+k(b'IHDR',struct.pack('>IIBBBBB',w,h,8,2,0,0,0))+k(b'IDAT',zlib.compress(raw,9))+k(b'IEND',b''))
def draw(src,out,kind):
    b=open(src,'rb').read();C,N=struct.unpack('ii',b[:8]);f=struct.unpack('%df'%(C*C*2),b[8:8+C*C*8]);a=struct.unpack('%df'%(N*3),b[8+C*C*8:])
    S=6 if C==90 else 3;W=C*S;px=bytearray(b'\xff'*(W*W*3));mx=max(f[::2]) or 1
    for j in range(C):
        for i in range(C):
            m,n=f[(j*C+i)*2:(j*C+i)*2+2]
            if kind=='silt': r=colorsys.hsv_to_rgb((math.atan2(n,m)/2/math.pi)%1,min(1,math.hypot(m,n)*1.1),1)
            elif kind=='phys': g=1-min(1,m/mx)**.5;r=(g,g,g)
            else:r=(1,1,1)
            q=bytes(int(255*z) for z in r)*S
            for y in range(S):o=((j*S+y)*W+i*S)*3;px[o:o+3*S]=q
    for i in range(N):
        x,y,p=a[i*3:i*3+3];col=bytes(int(200*z) for z in colorsys.hsv_to_rgb((p/2/math.pi)%1,1,1)) if kind=='vic' else (b'\xd0\x20\x20' if kind=='phys' else b'\0\0\0')
        for t in range(0,14 if kind!='phys' else 1):
            X=int(x*W-t*math.cos(p));Y=int(y*W-t*math.sin(p))
            for u in range(-1,2) if t<4 and kind!='phys' else (0,):
                for v in range(-1,2) if t<4 and kind!='phys' else (0,):
                    o=(((Y+v)%W)*W+(X+u)%W)*3;px[o:o+3]=col
    png(P+'/figures/'+out,W,W,px)
draw('snap_silt_63.bin','silt-1s.png','silt');draw('snap_silt_625.bin','silt-10s.png','silt');draw('snap_silt_6250.bin','silt-100s.png','silt')
draw('snap_lock_12500.bin','silt-locked.png','silt');draw('snap_vic_6250.bin','vicsek.png','vic');draw('snap_phys_3750.bin','physarum.png','phys')
D=c.defaultdict(list);lock=[]
for fn in('sweep.txt','fine.txt'):
    for l in open(fn):
        d=dict(x.split('=') for x in l.split()[1:]);t=l.split()[0]
        if t in('omega','fine'):
            D['omega',float(d['w'])].append(d)
            if float(d['w'])>=1.2 and abs(float(d['Omega']))<.02:lock.append(math.remainder(float(d['arg']),math.pi/2))
        elif t in('lam','alpha'):D[t,float(d[{'lam':'lam','alpha':'a'}[t]])].append(d)
        elif t=='sig':D['sig'+d['w'],float(d['sig'])].append(d)
print('locked runs',len(lock),'offset from nearest axis (rad)',sorted(round(z,2) for z in lock))
for w in(1,1.1,1.2,1.25,1.3,1.4,1.5):print('w',w,'locked',sum(abs(float(d['Omega']))<.02 for d in D['omega',w]),'/',len(D['omega',w]))
for t in('omega','lam','alpha'):
    o=open(P+'/data/%s.dat'%t,'w');o.write('x Omega err theory fano\n')
    for k in sorted(k for k in D if k[0]==t):
        m,e=ms([float(d['Omega']) for d in D[k]]);v=[.55,4.5,.988];v[{'omega':0,'alpha':1,'lam':2}[t]]=k[1];o.write('%g %.4f %.4f %.4f %.2f\n'%(k[1],m,e,theory(*v),ms([float(d['fano']) for d in D[k]])[0]))
for w in('0','0.55','1.5'):
    o=open(P+'/data/noise-%s.dat'%w,'w');o.write('sigma phi err\n')
    for k in sorted(k for k in D if k[0]=='sig'+w):o.write('%g %.4f %.4f\n'%((k[1],)+ms([float(d['phi']) for d in D[k]])))
S=c.defaultdict(lambda:c.defaultdict(list))
for l in open('series.txt'):
    t,s,T,ph,ar,d=l.split();S[t][float(T)].append((float(ph),int(d),float(ar),int(s)))
for t,n in(('ts0','0'),('ts.55','0.55')):
    o=open(P+'/data/order-%s.dat'%n,'w');o.write('t phi defects\n')
    for T in sorted(S[t]):
        if T<=30:v=S[t][T];o.write('%.2f %.4f %.3f\n'%(T,sum(x[0] for x in v)/len(v),sum(x[1] for x in v)/len(v)))
for m,n in((0,'silt'),(9,'silt-w0'),(1,'vicsek'),(2,'chiral')):
    o=open(P+'/data/memory-%s.dat'%n,'w');o.write('t overlap err\n')
    for T in sorted(S['scr%d_0'%m]):
        if T>100:
            a={x[3]:x[2] for x in S['scr%d_0'%m][T]};b={x[3]:x[2] for x in S['scr%d_1'%m][T]};o.write('%.2f %.4f %.4f\n'%((T-100,)+ms([math.cos(a[s]-b[s]) for s in a])))
