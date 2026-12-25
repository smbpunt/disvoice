import json,sys
for f in sys.argv[1:]:
    L=[json.loads(l) for l in open(f)]; S=[e for e in L if e['k']=='sample']
    print(f,'visibility',[(round(e['rt'],1),e['m']) for e in L if e['k']=='log' and 'visib' in e['m']], 'states',[(round(e['rt'],1),e['s']) for e in L if e['k']=='state'])
    g=[(round(a['rt'],1),round(b['rt']-a['rt'],1),round(b['t']-a['t'],1),b['s']) for a,b in zip(S,S[1:]) if b['rt']-a['rt']>.6]
    print('   silences (at, seconds, video moved, state)',g[:8],'n',len(g),'last',round(S[-1]['rt'],1),round(S[-1]['t'],1),S[-1]['vis'])
