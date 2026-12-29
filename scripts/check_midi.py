"""Read-only smoke check for Musicus type-1 MIDI. No third-party packages."""
import argparse, io, json, struct
from pathlib import Path

def take(f,n):
    b=f.read(n)
    assert len(b)==n,"truncated event"
    return b

def byte(f):
    return take(f,1)[0]

def varint(f):
    n=0
    for _ in range(4):
        x=byte(f)
        n=(n<<7)|(x&127)
        if x<128:return n
    raise AssertionError("malformed variable-length value")

def chunk(f,kind):
    assert take(f,4)==kind
    return io.BytesIO(take(f,int.from_bytes(take(f,4),"big")))

def read(path):
    full=io.BytesIO(path.read_bytes())
    fmt,n,division=struct.unpack(">HHH",chunk(full,b"MThd").read())
    assert fmt==1 and division==960 and 2<=n<=13
    tracks=[]
    tempo=key=duration=meter=None
    channels=set()
    for i in range(n):
        tr=chunk(full,b"MTrk")
        t=0
        name=channel=program=None
        notes=[]
        playing={}
        while True:
            t+=varint(tr)
            status=byte(tr)
            if status==255:
                tag=byte(tr)
                value=take(tr,varint(tr))
                if tag==0x03:name=value.decode("utf8")
                elif tag==0x20:
                    assert i>0 and channel is None and value[0]<16
                    channel=value[0]
                    assert channel==9 or channel not in channels
                    channels.add(channel)
                elif tag==0x51:
                    assert i==0 and t==0 and tempo is None and len(value)==3
                    tempo=int.from_bytes(value,"big")
                    assert 200000<=tempo<=2000000
                elif tag==0x58:
                    assert i==0 and t==0 and len(value)==4
                    meter=(value[0],2**value[1])
                elif tag==0x59:
                    assert i==0 and t==0 and key is None
                    key=struct.unpack("bB",value)
                    assert -7<=key[0]<=7 and key[1]<=1
                elif tag==0x2f:
                    assert not value and not tr.read() and not playing and name
                    if i==0:duration=t
                    assert t==duration,"track length mismatch"
                    break
            else:
                assert i and status&15==channel
                op=status>>4
                if op==12:
                    assert t==0 and channel!=9
                    program=byte(tr)
                    assert program<128
                    continue
                assert op in [8,9]
                pitch,velocity=take(tr,2)
                assert pitch<128 and velocity<128
                if op==9 and velocity:
                    assert pitch not in playing,("overlapping retrigger",name,pitch,t)
                    playing[pitch]=(t,velocity)
                else:
                    a,v=playing.pop(pitch)
                    assert a<t
                    notes.append((a,t,pitch,v))
        assert tempo and meter and duration
        if i:
            assert (channel==9)==(program is None)
            tracks.append((name,channel,program,sorted(notes)))
    assert not full.read()
    return dict(bpm=6e7/tempo,key=key,meter=meter,timebase=tempo/1e6/division,tracks=tracks,duration=duration*tempo/1e6/division)

def preview(data,dest):
    parts=[]
    def pos(t):
        return round(t*data["timebase"]*44100)
    for name,ch,program,notes in data["tracks"]:
        parts.append(dict(route="Drums" if ch==9 else "Notes",program=program or 0,engine="Dettato Drums" if ch==9 else "Dettato + Evidence",
                          detail="Full",notes=[dict(start=pos(a),end=pos(b),pitch=p,velocity=v) for a,b,p,v in notes]))
    dest.write_text(json.dumps(parts),encoding="utf8")

def main():
    a=argparse.ArgumentParser(description=__doc__)
    a.add_argument("midi",type=Path)
    a.add_argument("--preview",type=Path)
    a.add_argument("--bpm",type=float)
    a.add_argument("--tracks",type=int)
    a.add_argument("--seconds",type=float)
    args=a.parse_args()
    data=read(args.midi)
    if args.tracks:assert args.tracks==len(data["tracks"])
    if args.bpm:assert abs(args.bpm-data["bpm"])<0.001
    if args.seconds:assert abs(args.seconds-data["duration"])<=data["timebase"]*.501
    print(args.midi.name,round(data["bpm"],3),"BPM",data["meter"],"key (fifths, minor)",data["key"],round(data["duration"],5),"s")
    for name,ch,program,notes in data["tracks"]:
        print(f"{name:22}  channel {ch+1:2}   {len(notes):5} notes")
    if args.preview:preview(data,args.preview)
if __name__=="__main__":main()
