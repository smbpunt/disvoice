import json,sys
for f in sys.argv[1:]:
    L=[json.loads(l) for l in open(f)]; bins={}
    for e in L:
        if e['k']=='sample' and e['v']['s']==1 and e['v']['t'] is not None: bins.setdefault(int(e['rt']//3)*3,[]).append((e['v']['t']-e['v']['target'],e['rt']-L[0]['rt']-(e['v']['now']-L[0]['wall'])/1000))
    print(f,' '.join('%d:%+.2f(%d,%.0fms)'%(k,sum(x[0] for x in v)/len(v),len(v),1000*sum(x[1] for x in v)/len(v)) for k,v in sorted(bins.items())))
