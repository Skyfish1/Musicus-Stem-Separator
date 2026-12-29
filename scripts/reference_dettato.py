"""Create optional upstream comparison data from four aligned Musicus WAVs.

Use Dettato 2.0.1 and the three snapshots listed in CREDITS.md. Set
DETTATO_WEIGHTS to their parent directory. No fixtures ship in the app.
"""
import argparse
from pathlib import Path
import torch,numpy as np,soundfile as sf,time,os,json,soxr
from dettato.transcriber import Transcriber
from dettato.drums import DrumTranscriber
from dettato.evidence import EvidenceRepairer
from dettato.evidence.features import evidence_from_run
from dettato.drums.features import features
from dettato.grouper.retune import ratio,resample
torch.set_num_threads(1)
target=Path(os.getenv("CARGO_TARGET_DIR",Path(__file__).resolve().parents[1]/"target")).resolve()
parser=argparse.ArgumentParser(description=__doc__)
parser.add_argument("wav_folder",type=Path)
parser.add_argument("--out",type=Path,default=target/"separator"/"det-reference")
args=parser.parse_args()
ref=args.out
ref.mkdir(exist_ok=True,parents=True)
s=args.wav_folder

def read(name):
    filename,=s.glob("*"+name+".wav")
    data,rate=sf.read(filename,dtype="float32",always_2d=True)
    if rate!=44100 or len(data)<8*rate:
        raise ValueError("Use 44.1 kHz stems of at least 8 seconds.")
    return data.mean(1)
t=time.perf_counter()
print("Input",s,flush=True)
drums=read("Drums");drums.tofile(ref/"drums.f32")
kit=DrumTranscriber.from_pretrained()
feats=features(drums).astype("float32")
feats.tofile(ref/"drums_features.f32")
hits=kit.transcribe(drums)
(ref/"hits.json").write_text(json.dumps(hits))
print("Drums",kit.last_info,len(hits),hits[:2],time.perf_counter()-t,flush=True)
notes=Transcriber.from_pretrained();ev=EvidenceRepairer.from_pretrained()
for name in ["Bass","Other","Vocals"]:
    a=read(name);a.tofile(ref/(name+".f32"))
    m=soxr.resample(a,44100,16000,quality="HQ")
    delta,strength,shift,r=ratio(m)
    y=resample(m,r) if shift else m
    y.tofile(ref/(name+".mono"))
    print(name,delta,strength,shift,r,flush=True)
    if name=="Bass":
        f=notes.model.front(torch.tensor(y[:128000])[None]);f.numpy().tofile(ref/"hcqt.f32")
    pred,taps=notes.run(y,batch=1,taps=("hidden",))
    np.stack(list(pred.values()),-1).tofile(ref/(name+".maps"))
    res,feats=evidence_from_run(notes,pred,taps["hidden"])
    feats.tofile(ref/(name+".evidence"))
    out,raw,info=ev._run(res,feats)
    for group,ns in [('raw',raw),('repaired',out)]:
        (ref/(name+"."+group+".json")).write_text(json.dumps({k:arr.tolist() for k,arr in ns.items()}))
    del pred,taps
    print(name,info,time.perf_counter()-t,list(zip(out["pitch"],out["onset"]))[:6],flush=True)

