"""Build offline-capable Musicus binaries. Python 3.11+ runs only at build time."""
from pathlib import Path
import argparse, hashlib, os, platform, plistlib, re, shutil, subprocess, sys, tarfile, tempfile, tomllib, urllib.request, zipfile
from notices import collect

ROOT=Path(__file__).resolve().parents[1]
TARGET=Path(os.getenv("CARGO_TARGET_DIR",ROOT/"target")).absolute()
CACHE=TARGET/"separator"
PROJECT="Musicus Stem Separator"
SLUG="Musicus-Stem-Separator"
VERSION=tomllib.loads((ROOT/"Cargo.toml").read_text(encoding="utf8"))["package"]["version"]
MODELS=[
 ("htdemucs_fp16weights.onnx","d05c269d0178d2a72ad484b10b11dd370193fc923201c3b27a99f848745db70a",
    "StemSplitio/htdemucs-onnx","d54ed9eb60e258ea82131c6ee14578628816456a","separator/models"),
 ("htdemucs_6s_fp16weights.onnx","7ce55792e2231c93fbf92de95f5fd5b3a5e6c89f7db690dfd693e8f1dce56869",
    "StemSplitio/htdemucs-6s-onnx","49df9b6989cf2150840ea65b0bef77a2e471b678","separator/six"),
]
MAC="onnxruntime-osx-arm64-1.22.0"
WIN="onnxruntime-win-x64-MT-Release-1.28.2"
RT={
 "mac":(MAC,"mac.tgz","cab6dcbd77e7ec775390e7b73a8939d45fec3379b017c7cb74f5b204c1a1cc07",
     f"https://github.com/microsoft/onnxruntime/releases/download/v1.22.0/{MAC}.tgz",["libonnxruntime.1.22.0.dylib"]),
 "win":(WIN,"win-mt.tar.bz2","cd7f757f7a38ce14238bc9198bee197a9430b42ec3ecadea3408dd2e832eb02e",
     f"https://github.com/csukuangfj/onnxruntime-libs/releases/download/v1.28.2/{WIN}.tar.bz2",
     ["onnxruntime.dll","onnxruntime_providers_shared.dll"])
}
def sha(path):
    with path.open("rb") as f:return hashlib.file_digest(f,"sha256").hexdigest()
def fetch(path,expected,url,offline):
    if not path.is_file():
        if offline:raise SystemExit(f"Missing build input {path}")
        print("Fetching",url,flush=True)
        path.parent.mkdir(parents=True,exist_ok=True)
        with tempfile.TemporaryDirectory(dir=path.parent) as tmp:
            data=Path(tmp)/"download.part"
            with urllib.request.urlopen(url,timeout=180) as src,data.open("wb") as dest:
                shutil.copyfileobj(src,dest,1024*1024)
            if sha(data)!=expected:raise SystemExit(f"Unexpected download digest for {path.name}")
            os.replace(data,path)
    elif sha(path)!=expected:
        raise SystemExit(f"Unexpected SHA-256 for {path}. Keep your file and check its provenance.")
    return path
def weights(offline):
    models=[]
    for name,digest,repo,revision,rel in MODELS:
        path=TARGET/rel/name
        if (ROOT/"models"/name).is_file():path=ROOT/"models"/name
        url=f"https://huggingface.co/{repo}/resolve/{revision}/{name}"
        models.append(fetch(path,digest,url,offline))
    for name,digest in {
        "dettato.onnx":"d339489713a18dc3488691ddabafb7f260b6c7122b9eb766909921dff9d1ccb4",
        "dettato-drums.onnx":"49a735a4561d86709ddaa18fd94f1d77ad2d8561f7045d8c9f3b62d990d7031e",
        "dettato-evidence.onnx":"f81920e2abedb706eac3f91d935cbd7b925df2ab86c8b40523334d9f02dc5db5",
    }.items():
        models.append(fetch(ROOT/"assets"/"Dettato"/name,digest,None,True))
    return models
def runtime(which,offline):
    name,filename,digest,url,binaries=RT[which]
    archive=fetch(CACHE/"rt"/filename,digest,url,offline)
    out=CACHE/"verified"/name
    (out/"lib").mkdir(parents=True,exist_ok=True)
    with tarfile.open(archive) as a:
        for item in ["LICENSE","GIT_COMMIT_ID","ThirdPartyNotices.txt"]+["lib/"+file for file in binaries]:
            entry=a.getmember(name+"/"+item)
            if not entry.isfile():raise SystemExit(f"Unexpected archive member {item}")
            with a.extractfile(entry) as src,(out/item).open("wb") as dest:shutil.copyfileobj(src,dest)
    return out
def run(*args):
    subprocess.run(args,cwd=ROOT,check=True)
def cargo(options,which,stage):
    target="aarch64-apple-darwin" if which=="mac" else options.windows_target
    ext=".exe" if which=="win" else ""
    cmd=["cargo","rustc","--release","--features","portable","--locked","--bin","musicus-stems"]
    if options.offline:cmd.append("--offline")
    # Use the native Cargo output layout where possible.
    native=subprocess.check_output(["rustc","-vV"],text=True).split("host: ")[1].splitlines()[0]
    root=TARGET
    if native!=target:cmd+=["--target",target];root=TARGET/target
    helper=cmd.copy()
    helper[helper.index("musicus-stems")]="musicus-deformer"
    run(*helper)
    if which=="win":
        rc=stage/"Musicus.rc"
        rc.write_text('1 ICON "'+(ROOT/"assets/Musicus.ico").as_posix()+'"\n',encoding="utf8")
        obj=stage/"Musicus.res"
        if target.endswith("gnu"):
            tool=shutil.which("x86_64-w64-mingw32-windres") or "windres"
            run(tool,"-i",rc,"-O","coff","-o",obj)
        elif shutil.which("rc.exe"):
            run("rc.exe","/nologo","/fo"+str(obj),rc)
        if obj.exists():cmd+=["--","-C","link-arg="+str(obj)]
    run(*cmd)
    return root/"release"/("musicus-stems"+ext),target
def documents(base):
    for name in ("README.md","LICENSE","CREDITS.md"):
        shutil.copyfile(ROOT/name,base/name)
    docs=base/"docs"
    docs.mkdir(exist_ok=True)
    for file in (ROOT/"docs").iterdir():
        if file.is_file() and file.suffix in {".md",".png"}:
            shutil.copyfile(file,docs/file.name)

def mac(base,models,rt,exe,target):
    bundle=base/(PROJECT+".app")
    app=bundle/"Contents"
    files=app/"Resources"
    for name in ["MacOS","Resources/Models","Frameworks"]:(app/name).mkdir(parents=True,exist_ok=True)
    output=app/"MacOS"/"MusicusStemSeparator"
    helper=app/"MacOS/musicus-deformer"
    shutil.copyfile(exe.with_name(helper.name),helper)
    helper.chmod(0o755)
    run("codesign","--force","--sign","-",helper)
    shutil.copyfile(exe,output);output.chmod(0o755)
    shutil.copyfile(ROOT/"assets/Musicus.icns",files/"Musicus.icns")
    for model in models:shutil.copyfile(model,files/"Models"/model.name)
    lib=app/"Frameworks/libonnxruntime.dylib"
    shutil.copyfile(rt/"lib"/RT["mac"][-1][0],lib);lib.chmod(0o755)
    collect(files/"Licenses",target,rt)
    documents(files)
    info=dict(CFBundleExecutable=output.name,CFBundleIdentifier="local.musicus.stemseparator",
              CFBundleName=PROJECT,CFBundleDisplayName=PROJECT,CFBundleIconFile="Musicus",
              CFBundlePackageType="APPL",CFBundleShortVersionString=VERSION,CFBundleVersion=VERSION,
              CFBundleDevelopmentRegion="de",CFBundleInfoDictionaryVersion="6.0",LSMinimumSystemVersion="13.3",
              NSHighResolutionCapable=True,NSSupportsAutomaticGraphicsSwitching=True)
    (app/"Info.plist").write_bytes(plistlib.dumps(info))
    run("codesign","--force","--sign","-",lib)
    run("codesign","--force","--sign","-",bundle)
    run("codesign","--verify","--deep","--strict","--verbose=2",bundle)
    return bundle
def win(base,models,rt,exe,target):
    directory=base/"Windows"
    directory.mkdir(parents=True,exist_ok=True)
    collect(directory/"Licenses",target,rt)
    # The PE remains executable. ZIP offsets are absolute including the PE prefix.
    # Support native AV scanners and random access without unmarshalling a model.
    bundle=directory/(PROJECT+".exe")
    shutil.copyfile(exe.with_name("musicus-deformer.exe"),directory/"musicus-deformer.exe")
    shutil.copyfile(exe,bundle)
    with zipfile.ZipFile(bundle,"a",compression=zipfile.ZIP_STORED) as z:
        for model in models:z.write(model,"Models/"+model.name)
        for name in RT["win"][-1]:z.write(rt/"lib"/name,name)
        for path in sorted((directory/"Licenses").glob("*")):z.write(path,"Licenses/"+path.name)
    bundle.chmod(0o755)
    documents(directory)
    return directory
def package_directory(src,archive,prefix):
    with zipfile.ZipFile(archive,"w",compression=zipfile.ZIP_DEFLATED,compresslevel=3) as z:
        for path in sorted(src.rglob("*")):
            if path.is_file() and path.name!=".DS_Store":z.write(path,prefix+"/"+path.relative_to(src).as_posix())
def package_source(dest):
    paths=[ROOT/file for file in ["build.rs","Cargo.toml","Cargo.lock","LICENSE","CREDITS.md","README.md",".gitignore"]]
    for sub in ["src","assets","tests","scripts","docs","vendor",".cargo"]:
        paths.extend(p for p in (ROOT/sub).rglob("*") if p.is_file() and "__pycache__" not in p.parts
                     and p.name not in {".DS_Store","audio_template.py"} and p.suffix.lower() not in {".pyc",".tmp",".pt",".pth",".safetensors"})
    # A parent checkout can hide a wrong include path. Require every compile-time
    # asset to be present inside this standalone source distribution.
    members={path.resolve() for path in paths if path.is_file()}
    for rust in (ROOT/"src").rglob("*.rs"):
        for relative in re.findall(r'include_(?:bytes|str)!\(\s*"([^"]+)"',rust.read_text(encoding="utf8")):
            asset=(rust.parent/relative).resolve()
            if not asset.is_relative_to(ROOT) or asset not in members:
                raise SystemExit(f"{rust.name} refers to an asset outside the source package: {relative}")
    with zipfile.ZipFile(dest,"w",compression=zipfile.ZIP_DEFLATED,strict_timestamps=False) as z:
        for path in sorted(paths):
            if path.exists():z.write(path,"Stem-Separator/"+path.relative_to(ROOT).as_posix())
def install(src,dest):
    """Only replace an earlier product with the matching name. Restore it on failure."""
    dest.parent.mkdir(exist_ok=True,parents=True)
    if dest.is_symlink():raise RuntimeError(f"Refusing to replace symlink {dest}")
    if not dest.exists():src.rename(dest);return
    if dest.is_dir():
        marker=dest/("Contents/MacOS/MusicusStemSeparator" if dest.suffix==".app" else PROJECT+".exe")
        if not marker.is_file():raise RuntimeError(f"Unexpected existing folder {dest}")
        backup=src.with_name(src.name+"-previous")
        dest.rename(backup)
        try:src.rename(dest)
        except BaseException:
            backup.rename(dest);raise
    else:os.replace(src,dest)
def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("products",nargs="+",choices=["mac","win","source"])
    parser.add_argument("--out",type=Path,default=ROOT/"dist")
    parser.add_argument("--offline",action="store_true")
    parser.add_argument("--no-archive",action="store_true")
    parser.add_argument("--windows-target",default="x86_64-pc-windows-msvc" if sys.platform=="win32" else "x86_64-pc-windows-gnu",
                        choices=["x86_64-pc-windows-gnu","x86_64-pc-windows-msvc"])
    args=parser.parse_args()
    os.environ["CARGO_TARGET_DIR"]=str(TARGET)
    os.environ.setdefault("CARGO_BUILD_JOBS","1")
    dest=args.out.resolve()
    dest.mkdir(parents=True,exist_ok=True)
    models=weights(args.offline) if set(args.products)&{"mac","win"} else []
    for which in dict.fromkeys(args.products):
        with tempfile.TemporaryDirectory(prefix=".stem-build-",dir=dest) as tmp:
            stage=Path(tmp)
            if which=="source":
                z=stage/(SLUG+"-Source.zip");package_source(z);install(z,dest/z.name)
                print(dest/z.name,flush=True);continue
            if which=="mac" and platform.system()!="Darwin":raise SystemExit("Sign the macOS build on a Mac.")
            rt=runtime(which,args.offline)
            exe,target=cargo(args,which,stage)
            product=(mac if which=="mac" else win)(stage,models,rt,exe,target)
            if not args.no_archive:
                z=stage/(SLUG+("-macOS.zip" if which=="mac" else "-Windows-x64.zip"))
                package_directory(product,z,product.name if which=="mac" else PROJECT)
                install(z,dest/z.name)
            place=dest/"Stem-Separator"/product.name
            install(product,place)
            print(place,flush=True)
if __name__=="__main__":main()

