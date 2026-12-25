import json,sys,bisect
def load(f): return [json.loads(l) for l in open(f)]
A,B=load(sys.argv[1]),load(sys.argv[2])
def S(L): return [(e['v']['now']/1000,e['v']['t'],e['v']['s'],e['v']['d'],e['v']['target']) for e in L if e['k']=='sample' and e['v']['t'] is not None]
a,b=S(A),S(B)
ta=[x[0] for x in a]
# time since both are in play, moving
gaps=[]
for x in b:
    i=bisect.bisect(ta,x[0])
    if 0<i<len(a) and x[2]==1 and a[i][2]==1 and a[i-1][2]==1 and 0<=a[i][1]-a[i-1][1]<1.2*max(.3,(a[i][0]-a[i-1][0]))*2:
        p,q=a[i-1],a[i]; t=p[1]+(q[1]-p[1])*(x[0]-p[0])/max(1e-6,q[0]-p[0]); gaps.append((x[0],x[1]-t))
marks=[e['wall']/1000 for L in (A,B) for e in L if e['k'] in('clock','test','ours') or (e['k']=='state' and e['v']['s']!=1)]
calm=[(w,v) for w,v in gaps if not any(0<=w-m<3 for m in marks)]
c=sorted(abs(v) for _,v in calm)
if c: print('calm (3 s after any order or loading): n=%d median=%.3f p95=%.3f max=%.3f under1s=%.1f%%'%(len(c),c[len(c)//2],c[int(len(c)*.95)],c[-1],100*sum(v<1 for v in c)/len(c)))
g=sorted(abs(v) for _,v in gaps)
if g:
    n=len(g); print('gap A/B: n=%d median=%.3f p95=%.3f max=%.3f under1s=%.1f%% under0.5=%.1f%%'%(n,g[n//2],g[int(n*.95)],g[-1],100*sum(v<1 for v in g)/n,100*sum(v<.5 for v in g)/n))
for nm,L in (('A',A),('B',B)):
    w0=L[0]['wall']
    if '-v' in sys.argv:
        for e in L:
            if e['k'] in('ours','sent','note','clock','test','state','rate','error','host','quality') or (e['k']=='log'):
                v=e['v']; 
                if e['k']=='state': v=(v['s'],round(v['t'],2),v['d'])
                print(nm,'%.2f'%e['rt'],e['k'],str(v)[:150])
