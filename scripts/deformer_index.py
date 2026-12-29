"""Regenerate the offset table for one verified, unmodified DeFormer-M checkpoint.
This development check needs PyTorch. Neither the app nor its build loads Python.
"""
from pathlib import Path
import hashlib,sys,struct,zipfile

path=Path(sys.argv[1])
EXPECTED='71e7349625f591af13ecfb2a6dee3411f80609be7066bb278826ef0952d6f7ae'
with path.open('rb') as handle:
    if hashlib.file_digest(handle, 'sha256').hexdigest()!=EXPECTED:
        raise SystemExit('Only the original DeFormer-M v1.0.0 checkpoint is supported')
import torch
m=torch.load(path,map_location='cpu',weights_only=True,mmap=True)
records=[]
with zipfile.ZipFile(path) as z,path.open('rb') as binary:
    storage=[i for i in z.infolist() if '/data/' in i.filename]
    assert len(storage)==len(m['model'])
    for j,(name,data) in enumerate(m['model'].items()):
        info=storage[j]
        assert info.filename.endswith('/'+str(j))
        assert info.compress_type==zipfile.ZIP_STORED
        binary.seek(info.header_offset+26)
        a,b=struct.unpack('<HH',binary.read(4))
        offset=binary.tell()+a+b
        assert offset%64==0 and data.is_contiguous() and data.dtype==torch.float32
        binary.seek(offset)
        assert binary.read(info.file_size)==data.numpy().tobytes()
        records.append(f"{name} {offset//4} {info.file_size//4}")
print(len(records),'checked tensors')
out=Path(__file__).resolve().parent.parent/'src/deformer/weights.txt'
out.write_text('\n'.join(records)+'\n')
