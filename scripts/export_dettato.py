"""Offline build conversion for Dettato 2.0.1 (Apache-2.0, Copyright 2026 KobiMusic).

Based on https://github.com/kobimusic/dettato/tree/097b0bd3061ff367e36d4f9a1b9970aa0a62ae1a
Changes for Musicus: neural layers as CPU ONNX graphs, output note maps and hidden
vectors for per-stem repair, pack the drum kit and three orchestral experts, export
numerical candidates, leave feature extraction and track naming to Rust.
Requires DETTATO_WEIGHTS pointing to the three unmodified model directories.
"""
from pathlib import Path
import os,sys,time,hashlib
import numpy as np
import torch
from torch import nn
import onnx,onnxruntime as ort
from dettato.transcriber import Transcriber
from dettato.transcriber.core import HEADS
from dettato.transcriber.model import PitchMix
from dettato.drums import DrumTranscriber
from dettato.drums.model import FamilyHeads
from dettato.evidence import EvidenceRepairer
from dettato.evidence import model as em
OUT=Path(__file__).resolve().parents[1]/"assets/Dettato"
OUT.mkdir(parents=True,exist_ok=True)
root=Path(os.environ["DETTATO_WEIGHTS"])
hashes={
 "dettato":("696d22c5341c6e3df1bdb5670cb7945b65aa36f06811dfa5dfe73dc06cd53be5","d56621d0485d9372c96a5a49279217bed7848b3a6c0290af44caf9f63facb0ff"),
 "dettato-drums":("fbdf6243f721dc2e445270671a9361104028d331b6b9d4641ce24102cdef9613","99e1e546a015c9527cde1e58d52e0a6f00ba41f375c685604abd54dd4a0b61e2"),
 "dettato-evidence":("25f06767a6ad72a9d409701b11ae500bd54622b3d7ddde8dd51152a148a3833a","5052292c6442556ffc86a849842b227f8a78a31580caa69b63057b2462c769cd")
}
torch.manual_seed(23)
torch.set_num_threads(1)

class Notes(nn.Module):
    def __init__(self):
        super().__init__()
        self.net=Transcriber.from_pretrained("cpu").model
        self.net.front=nn.Identity()
    def forward(self,x):
        hidden={}
        maps=self.net(x,hidden)
        return torch.stack([maps[h].sigmoid() for h in HEADS],-1),hidden["hidden"].permute(0,2,3,1)

class Drums(nn.Module):
    def __init__(self):
        super().__init__()
        model=DrumTranscriber.from_pretrained("cpu")
        self.kit=model.kit
        self.experts=nn.ModuleList(model.experts)
    def forward(self,x):
        k,v=self.kit(x[:,:,:160])
        others=[exp(x) for exp in self.experts]
        avg=lambda name:torch.stack([a[name].sigmoid() for a in others]).mean(0)
        return avg("router"),torch.cat([k.sigmoid(),v.sigmoid(),avg("drum"),avg("velocity"),avg("timpani")],-1)

class Evidence(nn.Module):
    def __init__(self):
        super().__init__()
        self.net=EvidenceRepairer.from_pretrained("cpu").model
        self.register_buffer("cent",torch.tensor(em.DUR_CENT))
        self.register_buffer("table",self.net._dur_matrix(torch.device("cpu")))
    def forward(self,x):
        pitch=x[:,:,0].long()
        b=dict(inst=torch.zeros_like(pitch),pitch=pitch,vel=x[:,:,1].long(),on=x[:,:,2],dur=x[:,:,3],
               mask=torch.ones_like(pitch,dtype=torch.bool),ev=x[:,:,4:])
        y=self.net(b)
        peak=lambda v,h:em._box_argmax(v.softmax(-1),h)[0].float()
        on=b["on"]+peak(y["don"],10)*em.DON_STEP-em.DON_MAX
        dur=b["dur"].clamp(min=1e-4)*torch.exp(peak(y["dur"],3)*em.DR_STEP-em.DR_MAX)
        keep=torch.stack((on,on+dur,pitch.float(),y["keep"].sigmoid()),-1).unsqueeze(-2)
        extra=y["ins"]
        j=1+em.N_INS_P;k=j+em.N_INS_T
        p=(pitch[...,None]+extra[...,1:j].argmax(-1)-em.INS_P_MAX).clamp(0,127)
        u=b["on"][...,None]+peak(extra[...,j:k],5)*em.INS_T_STEP+em.INS_T_MIN
        d=self.cent[(extra[...,k:].softmax(-1)@self.table).argmax(-1)]
        add=torch.stack((u,u+d,p.float(),extra[...,0].sigmoid()),-1)
        return (torch.cat([keep,add],-2),)

def mix(self,x):
    # Matrix products avoid ONNX's generalized einsum operator. Keep the 14
    # shared shift matrices in factorized form in the file.
    w=(self.taps@self.S.flatten(1)).view(368,88,88)
    return torch.matmul(x,w.transpose(1,2))
def family(self,h):
    # Same mapping as FamilyHeads.index_copy, without writing to the input.
    z=self.rest(h)
    parts=[hd(torch.cat([tw(h)[0],h],-1)) for tw,hd in zip(self.towers,self.heads)]
    idx=list(range(61))
    for i,lane in enumerate(self.idx.tolist()):idx[lane]=61+i
    return torch.index_select(torch.cat([z,*parts],-1),-1,torch.tensor(idx,dtype=torch.long))
def random_x(stage,n):
    if stage=="notes":return torch.randn(1,9,800,288)*3-4
    if stage=="drums":return torch.randn(1,n,280)*3-4
    x=torch.randn(1,n,773)
    x[:,:,0]=torch.randint(29,88,(1,n));x[:,:,1]=torch.randint(1,128,(1,n))
    x[:,:,2]=torch.linspace(0,7.5,n);x[:,:,3]=torch.rand(1,n)+0.12
    return x
def write(stage):
    name,model,outputs,ns={"notes":("dettato",Notes,["maps","hidden"],[800]),
        "drums":("dettato-drums",Drums,["router","hits"],[160,2500]),
        "evidence":("dettato-evidence",Evidence,["edits"],[23,1,310])}[stage]
    for file,h in zip(["model.safetensors","config.json"],hashes[name]):
        assert hashlib.sha256((root/name/file).read_bytes()).hexdigest()==h
    print("Converting",name,flush=True)
    path=OUT/(name+".onnx")
    module=model().eval()
    xs=[random_x(stage,n) for n in ns]
    reference=[[a.numpy() for a in module(x)] for x in xs]
    if stage=="notes":PitchMix.forward=mix
    if stage=="drums":FamilyHeads.forward=family
    dyn=None if stage=="notes" else {"features":{1:"rows"},outputs[-1]:{1:"length"}}
    torch.onnx.export(module,(xs[0],),str(path),input_names=["features"],output_names=outputs,
        opset_version=18,dynamo=False,dynamic_axes=dyn,do_constant_folding=stage!="notes")
    net=onnx.load(path)
    net.doc_string="KobiMusic Dettato, Apache-2.0. Musicus adaptation. See NOTICE-Dettato.txt."
    onnx.checker.check_model(net);onnx.save(net,path)
    so=ort.SessionOptions();so.intra_op_num_threads=1;so.inter_op_num_threads=1
    so.add_session_config_entry("session.intra_op.allow_spinning","0")
    session=ort.InferenceSession(str(path),sess_options=so,providers=["CPUExecutionProvider"])
    for x,expected in zip(xs,reference):
        clock=time.perf_counter()
        actual=session.run(None,{"features":x.numpy()})
        print(name,"input",tuple(x.shape),"CPU",round(time.perf_counter()-clock,3),flush=True)
        for a,b in zip(actual,expected):
            assert a.shape==b.shape and np.isfinite(a).all()
            print(a.shape,"peak and mean absolute difference",float(abs(a-b).max()),float(abs(a-b).mean()),flush=True)
            if stage!="evidence":assert abs(a-b).max()<.003
            else:
                # Check classification separately. Almost tied duration candidates
                # can differ by a bin due to accumulation order in an exported graph.
                assert abs(a[...,3]-b[...,3]).max()<.003
    print(hashlib.sha256(path.read_bytes()).hexdigest(),path.name,path.stat().st_size,flush=True)

if __name__=="__main__":
    with torch.no_grad():
        for stage in sys.argv[1:] or ["notes","drums","evidence"]:write(stage)

