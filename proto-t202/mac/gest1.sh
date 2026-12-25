B=target/release/proto-t202; V=${1:-aqz-KE-bpKQ}
P=player.
$B --sync --serve --port 47203 --name A --control --video $V --out mac/g1-a.jsonl --server-out mac/g1.log --seconds 112 \
 --at "8=${P}pauseVideo()" --at "11=${P}playVideo()" --at "15=${P}seekTo(100,true)" --at "19=${P}seekTo(${P}getCurrentTime()-10,true)" --at "23=${P}setPlaybackRate(1.5)" --at "27=${P}pauseVideo()" --at "30=${P}playVideo()" --at "34=${P}setPlaybackRate(1)" \
 --at "38=${P}seekTo(${P}getCurrentTime()+5,true)" --at "42=${P}seekTo(${P}getCurrentTime()-5,true)" --at "46=${P}pauseVideo()" --at "48=${P}seekTo(300,true)" --at "52=${P}playVideo()" \
 --at "56=!hide" --at "60=!show" --at '64=ours:{"q":"control","action":"pause"}' --at '67=ours:{"q":"control","action":"resume"}' --at '70=ours:{"q":"control","action":"seek","pos":400}' --at '74=ours:{"q":"control","action":"speed","speed":2}' --at '78=ours:{"q":"control","action":"speed","speed":1}' \
 --at "82=!stop-net" --at '82.3=ours:{"q":"control","action":"seek","pos":560}' --at "90=!cont-net" --at "97=${P}pauseVideo()" --at "100=${P}playVideo()" --at "104=${P}setPlaybackRate(2)" --at "108=${P}setPlaybackRate(1)" &
sleep 1.5
$B --sync --port 47203 --name B --video $V --x 760 --out mac/g1-b.jsonl --seconds 109 --at "85=!cont-net"
wait
python3 mac/gap.py mac/g1-a.jsonl mac/g1-b.jsonl; python3 mac/gest.py mac/g1-a.jsonl mac/g1-b.jsonl
