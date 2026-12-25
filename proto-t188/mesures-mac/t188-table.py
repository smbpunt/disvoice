import re,sys
for f in sys.argv[1:]:
    print('==',f)
    cur=''
    for l in open(f):
        m=re.search(r'lines=(\w+)$',l.strip())
        if m: cur=m[1]; continue
        if 'phase=' not in l: continue
        g=lambda k:(re.search(r'\b'+k+r'="?([^" ]+)',l) or [0,'-'])[1]
        n=re.search(r'phase="([^"]*)"',l)[1]
        pace=re.search(r'pace=(\S+)',l)[1]
        load=re.search(r'load=\{ ([0-9.]+)',l)
        print(f"{cur:6}{n:22}{pace:14} act={g('active'):5} cpu {g('cpu'):6} gpu {g('gpu'):6} wsC {g('ws_cpu'):6} wsG {g('ws_gpu'):6} Mcyc {g('mcycles'):6} Mins {g('minstr'):6} mW {g('mw'):6} rss {g('resident'):4} fp {g('footprint'):4} draws {g('draws'):5} roots {g('roots'):3} bd {g('backdrops'):4} s/p {g('sent')}/{g('painted')} load {load[1] if load else '-'}")
