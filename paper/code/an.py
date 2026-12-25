import re,math,collections as c
D=c.defaultdict(list)
for l in open('sweep.txt'):
    t=l.split()[0];d=dict(x.split('=') for x in l.split()[1:]);D[(t,d['model'],d['w'],d['a'],d['lam'],d['sig'])].append(d)
def ms(v): m=sum(v)/len(v); return m,(sum((x-m)**2 for x in v)/(len(v)-1))**.5/len(v)**.5
def theory(w,a,l):
    g=-math.log(l)/.016;k=.35*350/8100/.016;G=g+k
    f=lambda O:min(a*k/math.hypot(G,w-O)*math.atan2(w-O,G),10.08)-O
    lo,hi=0,w
    for _ in range(80):
        m=(lo+hi)/2
        if f(m)>0:lo=m
        else:hi=m
    return lo
def sigc(w,a=4.5,l=.988):
    """critical noise from the linear stability of the disordered state"""
    k=.35*350/8100/.016;G=-math.log(l)/.016+k;lo,hi=1e-6,50
    for _ in range(99):
        d=(lo+hi)/2
        if d*G*(1+w*w/(G+d)**2)<a*k:lo=d
        else:hi=d
    return math.sqrt(2*lo)
if __name__=='__main__':
    print('sigma_c',[(w,round(sigc(w),3)) for w in(0,.55,1.5)])
    for k in sorted(D,key=lambda k:(k[0],k[1])+tuple(map(float,k[2:]))):
        v=D[k];print(*k,'n',len(v),*('%s %.4f(%.4f)'%((q,)+ms([float(x[q]) for x in v])) for q in('phi','Q','local','fano','Omega')),'theory %.4f'%theory(*map(float,k[2:5])))
