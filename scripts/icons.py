"""Refresh the native icons from the same Rust artwork used by the title bar."""
from pathlib import Path
import subprocess, struct, sys, tempfile
root=Path(__file__).resolve().parents[1]
with tempfile.TemporaryDirectory() as work:
    png={}
    for size in [16,32,48,64,128,256,512,1024]:
        path=Path(work)/f"{size}.png"
        subprocess.run([sys.argv[1],"--icon",str(path),str(size)],check=True)
        png[size]=path.read_bytes()
ico=[16,32,48,64,128,256]
header=struct.pack('<HHH',0,1,len(ico))
offset=len(header)+len(ico)*16
for n in ico:
    data=png[n]
    header+=struct.pack('<BBBBHHII',n%256,n%256,0,0,1,32,len(data),offset)
    offset+=len(data)
(root/"assets/Musicus.ico").write_bytes(header+b"".join(png[n] for n in ico))
items={"icp4":16,"icp5":32,"icp6":64,"ic07":128,"ic08":256,"ic09":512,"ic10":1024,"ic11":32,"ic12":64,"ic13":256,"ic14":512}
body=b""
for tag,k in items.items():
    body+=struct.pack(">4sI",tag.encode("ascii"),len(png[k])+8)+png[k]
(root/"assets/Musicus.icns").write_bytes(b"icns"+struct.pack(">I",len(body)+8)+body)

