"""Collect the dependency notices and the MPL-covered sources for one target."""
from pathlib import Path
import os, shutil, subprocess, tomllib, zipfile

def collect(dest: Path, target: str, runtime: Path):
    root=Path(__file__).resolve().parents[1]
    registry=Path(os.environ.get("CARGO_HOME",Path.home()/".cargo"))/"registry"/"src"
    tree=subprocess.check_output(["cargo","tree","--locked","--offline","--target",target,
        "--prefix","none","--format","{p}","--features","portable","--edges","normal,build"],text=True,cwd=root)
    crates=set()
    for row in tree.splitlines():
        if not row or row.startswith("["):
            continue
        name,ver=row.split()[:2]
        if name!="musicus-stems":
            crates.add((name,ver.removeprefix("v")))
    dest.mkdir(parents=True,exist_ok=True)
    for name in ["OFL.txt","LICENSE-DeFormer.txt","LICENSE-Demucs.txt","LICENSE-MPL.txt","LICENSE-Dettato.txt","NOTICE-Dettato.txt",
                 "CC0-drums.txt","CC0-meta.txt","CC0-vsco.txt","samples.json"]:
        shutil.copyfile(root/"assets"/name,dest/name)
    for name in ["LICENSE","ThirdPartyNotices.txt","GIT_COMMIT_ID"]:
        shutil.copyfile(runtime/name,dest/("ONNX-"+name+("" if name.endswith(".txt") else ".txt")))
    shutil.copyfile(root/"LICENSE",dest/"Musicus-MIT.txt")
    shutil.copyfile(root/"CREDITS.md",dest/"CREDITS.md")
    with zipfile.ZipFile(dest/"MPL-Sources.zip","w",compression=zipfile.ZIP_DEFLATED,strict_timestamps=False) as mpl, \
            (dest/"Rust-Notices.txt").open("w",encoding="utf8") as out:
        mpl.write(dest/"LICENSE-MPL.txt","LICENSE-MPL.txt")
        print("Musicus Stem Separator · Third-party Rust dependencies\n",file=out)
        print("Symphonia source is included in MPL-Sources.zip. The WebM reader carries a small change for Opus packet padding.",file=out)
        print("Lato is covered by OFL.txt. See CREDITS.md for models and additional libraries.",file=out)
        for name,ver in sorted(crates):
            base=(root/"vendor"/name if (root/"vendor"/name).is_dir() else next(registry.glob(f"*/{name}-{ver}")))
            meta=tomllib.loads((base/"Cargo.toml").read_text(encoding="utf8"))["package"]
            print("\n\n",name,ver,meta.get("license",""),file=out)
            print(f"https://crates.io/crates/{name}/{ver}",file=out)
            for author in meta.get("authors",[]):print(author,file=out)
            if "MPL-2.0" in meta.get("license",""):
                for f in sorted(base.rglob("*")):
                    if f.is_file() and not f.name.startswith("."):
                        mpl.write(f,f"{name}-{ver}/"+f.relative_to(base).as_posix())
            for lic in sorted(base.iterdir()):
                if lic.is_file() and lic.name.upper().startswith(("LICENSE","LICENCE","COPYING","NOTICE")):
                    print(lic.read_text(encoding="utf8",errors="replace"),file=out)
            if name=="epaint_default_fonts":
                for lic in sorted((base/"fonts").glob("*.txt")):
                    print(lic.name,lic.read_text(encoding="utf8",errors="replace"),file=out)
            if name=="opusic-sys":
                print("libopus 1.6.1",file=out)
                print((base/"opus/COPYING").read_text(encoding="utf8",errors="replace"),file=out)

