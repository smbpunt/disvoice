import re,collections,statistics as st
rows=[]
for f in 'bcd':
    rnd=[]
    for l in open(f'/tmp/t188-cost-{f}.txt'):
        if 'phase=' not in l: continue
        g=lambda k:float(re.search(r'\b'+k+r'="?([^" ]+)',l)[1])
        p=re.search(r'pace=(\S+)',l)[1]
        if 'Screen' in p: continue
        rnd.append((p,{k:g(k) for k in('cpu','gpu','ws_cpu','ws_gpu','mcycles','minstr','mw')}))
    for i in range(0,len(rnd)//4*4,4): rows.append(rnd[i:i+4])
acc=collections.defaultdict(list); d=collections.defaultdict(list)
for r in rows:
    fx=next(v for p,v in r if p=='Fixed')
    for p,v in r:
        acc[p].append(v)
        if p!='Fixed': d[p].append({k:v[k]-fx[k] for k in v})
print(len(rows),'rounds')
for p,vs in acc.items(): print('mean',p,len(vs),{k:round(st.mean(v[k] for v in vs),2) for k in vs[0]})
for p,vs in d.items():
    print('delta',p,{k:round(st.mean(v[k] for v in vs),2) for k in vs[0]}); print('   cpu deltas',sorted(round(v['cpu'],2) for v in vs),'gpu max',round(max(v['gpu'] for v in vs),2))
