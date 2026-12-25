import json,sys
kind={'pauseVideo':'pause','playVideo':'resume','seekTo':'seek','setPlaybackRate':'speed'}
for f in sys.argv[1:]:
    L=[json.loads(l) for l in open(f)]
    tests=[(e['rt'],e['v']) for e in L if e['k']=='test' and 'player.' in e['v']]
    got=[(e['rt'],e['v'].split()[1],e['v']) for e in L if e['k']=='note' and e['v'].startswith('GESTURE')]
    used=set(); ok=0; miss=[]
    for t,v in tests:
        k=next(kind[x] for x in kind if x in v)
        m=[i for i,g in enumerate(got) if g[1]==k and 0<=g[0]-t<4 and i not in used]
        if m: used.add(m[0]); ok+=1; 
        else: miss.append((round(t,1),v))
    d=sorted(got[i][0]-max(t for t,_ in tests if t<=got[i][0]) for i in used)
    print(f,'gestures',len(tests),'seen',ok,'missed',miss,'false',[got[i] for i in range(len(got)) if i not in used],'delay median/max',d and (round(d[len(d)//2],2),round(d[-1],2)))
