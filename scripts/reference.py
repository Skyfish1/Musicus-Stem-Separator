"""Dev-only reference tensors. Use an authorized stereo WAV, four seconds minimum."""
import sys,hashlib,argparse,os
from pathlib import Path
import numpy as np
import torch,torchaudio,soundfile as sf
target=Path(os.getenv("CARGO_TARGET_DIR",Path(__file__).resolve().parents[1]/"target")).resolve()
parser=argparse.ArgumentParser(description=__doc__)
parser.add_argument("audio",type=Path)
parser.add_argument("--start",type=float,default=0)
parser.add_argument("--repo",type=Path,default=target/"deformer/DeFormer")
parser.add_argument("--model",type=Path,default=target/"deformer/checkpoints/deformer_m.pt")
parser.add_argument("--existing",type=Path,help="Optional precomputed 12 by 2 by 176400 float .npy")
args=parser.parse_args()
sys.path.insert(0,str(args.repo))
from deformer import load_model
from deformer.model.deformer import PerSlotReadout
out=target/'separator/reference'
out.mkdir(exist_ok=True,parents=True)
def save(name,x):
    print(name,x.shape,float(x.abs().max()),flush=True)
    x.contiguous().numpy().tofile(out/(name+'.bin'))
torch.set_num_threads(1)
ckpt=args.model
with ckpt.open('rb') as f:
    assert hashlib.file_digest(f,'sha256').hexdigest()=='71e7349625f591af13ecfb2a6dee3411f80609be7066bb278826ef0952d6f7ae'
with torch.inference_mode():
    model=load_model(ckpt)
    wave,sr=sf.read(args.audio,dtype='float32',always_2d=True)
    start=round(args.start*44100)
    wav=torchaudio.functional.resample(torch.from_numpy(wave.T.copy()),sr,44100)[:,start:start+176400]
    assert start>=0 and wav.shape==(2,176400),"Choose four complete seconds of stereo audio"
    save('input',wav.T)
    spec=model._stft(torch.nn.functional.pad(wav.unsqueeze(0),(0,model.cfg.stft_padding())))
    save('spec',spec.permute(0,2,3,1))
    x=spec
    check=[]
    for i,block in enumerate(model.encoder):
        x,skip,sizes,before=block(x)
        save(f'skip{i}',skip.permute(0,2,3,1)[0,::11])
        save(f'down{i}',x.permute(0,2,3,1)[0,::11])
        check.append((skip,sizes,before))
    z=x.permute(0,2,3,1)
    attention=model.bottleneck.blocks[0].time_attn
    small=(model.bottleneck.expand(z[:,:1]).view(1,1,174,12,768).permute(0,3,1,2,4)+model.bottleneck.embed).reshape(1,2088,768)
    save('attention',attention(small))
    save('mlp',model.bottleneck.blocks[0].mlp(attention(small)))
    for j,(fusion,up,(skip,sizes,before)) in enumerate(zip(model.fusions,model.upsamplers,reversed(check))):
        fused=fusion(x,skip)
        save(f'fused{j}',fused.permute(0,2,3,1)[0,::11])
        if isinstance(up,PerSlotReadout):up=up.slots[0]
        x=up(fused,sizes,before)
        save(f'up{j}',x.permute(0,2,3,1)[0,::11])
    reference=np.load(args.existing,allow_pickle=False) if args.existing else model(wav[None])[0].cpu().numpy()
    assert reference.shape==(12,2,176400) and np.isfinite(reference).all()
    reference.transpose(0,2,1).astype("float32").tofile(out/'reference.bin')

