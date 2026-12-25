import json,sys,glob
# After each loading of more than 1.5 s: seconds from the picture moving again to less than 0.75 s off.
out=[]
for f in sys.argv[1:]:
    L=[json.loads(l) for l in open(f)]; S=[(e['rt'],e['v']['s'],e['v']['t']-e['v']['target']) for e in L if e['k']=='sample']
    start=None; wait=None
    for t,s,g in S:
        if s==3:
            if start is None: start=t
        else:
            if start is not None and t-start>1.5 and s==1: wait=(t,t-start)
            start=None
        if wait and s==1 and abs(g)<.75: out.append((f[4:],round(wait[0],1),'loaded %.1f s'%wait[1],'caught up in %.1f s'%(t-wait[0]))); wait=None
for o in out: print(*o)
