# 20 gestures drawn at random on A (has the control) and 8 on B, with loads.
import random,subprocess,sys,time
seed,video,port=int(sys.argv[1]),sys.argv[2],sys.argv[3]; random.seed(seed)
B='target/release/proto-t202'; a=[];b=[];t=7.;playing=True;rate=1.; n=0
def other(): return random.choice([r for r in (1,1.25,1.5,2) if r!=rate])
while n<20:
    k=random.choice(['pp','seek','rate','seek','load','button']) 
    if k=='pp': a+=[(t,'player.pauseVideo()'),(t+random.uniform(1.5,3),'player.playVideo()')]; t=a[-1][0]; n+=2
    elif k=='seek': d=random.choice([-10,-5,5,10,30,90]); a.append((t,f'player.seekTo(Math.max(0,player.getCurrentTime()+({d})),true)')); n+=1
    elif k=='rate': rate=other(); a.append((t,f'player.setPlaybackRate({rate})')); n+=1
    elif k=='load': a+=[(t,'!stop-net'),(t+.2,'ours:{"q":"control","action":"seek","pos":%d}'%random.randint(150,400)),(t+4,'!cont-net')]; t+=6
    elif k=='button': a+=[(t,'ours:{"q":"control","action":"pause"}'),(t+2,'ours:{"q":"control","action":"resume"}')]; t+=2
    t+=random.uniform(3,5)
end=t
u=t+1
for o in ['player.pauseVideo()','player.playVideo()','player.seekTo(player.getCurrentTime()+40,true)','player.setPlaybackRate(1.75)','player.pauseVideo()','player.playVideo()','player.seekTo(player.getCurrentTime()-15,true)','player.setPlaybackRate(2)']:
    b.append((u-1.5,o)); u+=4
end=u+4
def args(l): return [x for at,o in l for x in('--at',f'{at:.2f}={o}')]
pa=subprocess.Popen([B,'--sync','--serve','--port',port,'--name','A','--control','--video',video,'--out',f'mac/r{seed}-a.jsonl','--server-out',f'mac/r{seed}.log','--seconds',f'{end+3:.0f}']+args(a))
time.sleep(1.5)
pb=subprocess.Popen([B,'--sync','--port',port,'--name','B','--video',video,'--x','760','--out',f'mac/r{seed}-b.jsonl','--seconds',f'{end:.0f}']+args(b))
print('exit',pa.wait(),pb.wait())
for s in (['mac/gap.py',f'mac/r{seed}-a.jsonl',f'mac/r{seed}-b.jsonl'],['mac/gest.py',f'mac/r{seed}-a.jsonl',f'mac/r{seed}-b.jsonl']): print(subprocess.run(['python3']+s,capture_output=True,text=True).stdout)
