import json,sys
for f in sys.argv[1:]:
    L=[json.loads(l) for l in open(f)]
    first=next((e for e in L if e['k']=='sample' and e['s']==1 and e['t']>0.3),None)
    st=[(e['rt'],e['s'],round(e['t'],2),e['d']) for e in L if e['k']=='state']
    er=[(e['rt'],e['code'],e['d'],e['s']) for e in L if e['k']=='error']
    S=[e for e in L if e['k']=='sample']
    ds=[]; 
    for e in S:
        if not ds or ds[-1][1]!=e['d']: ds.append((e['rt'],e['d']))
    last=S[-1] if S else {}
    print(f, 'first', first and first['rt'], 'err',er,'blocked',any(e['k']=='blocked' for e in L))
    print('   states',st[:14]); print('   durations',ds[:8],'last t',last.get('t'),'q',last.get('q'),'vol',last.get('v'),'mute',last.get('m'))
    for e in L:
        if e['k']=='log' and ('csp' in e['m'] or 'error' in e['m']): print('   ',e['m'][:200])
