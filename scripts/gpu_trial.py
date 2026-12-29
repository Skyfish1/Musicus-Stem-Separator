"""Build a separate Windows benchmark with checked Microsoft NuGet runtimes."""
import argparse
import shutil
import sys
from zipfile import ZipFile
from pathlib import Path
import bundle

PACKAGES = [
    ("ort", "microsoft.ml.onnxruntime.directml", "1.22.0",
     "29f9872d786236b79aa83f94482f3a17c14297e4833768d6d0ed4883ee732e60",
     ["runtimes/win-x64/native/onnxruntime.dll", "runtimes/win-x64/native/onnxruntime_providers_shared.dll",
      "LICENSE","ThirdPartyNotices.txt"]),
    ("dml", "microsoft.ai.directml", "1.15.4",
     "4e7cb7ddce8cf837a7a75dc029209b520ca0101470fcdf275c1f49736a3615b9",
     ["bin/x64-win/DirectML.dll","LICENSE.txt","LICENSE-CODE.txt","ThirdPartyNotices.txt"])
]

def add_trial(folder, offline):
    from ht_partitions import extract
    extract(folder / (bundle.PROJECT + ".exe"), folder)
    dest = folder / "DirectML"
    dest.mkdir(exist_ok=True)
    for key, package, version, sha, members in PACKAGES:
        url = f"https://api.nuget.org/v3-flatcontainer/{package}/{version}/{package}.{version}.nupkg"
        archive = bundle.fetch(bundle.CACHE / "dml" / (key+".zip"),sha,url,offline)
        with ZipFile(archive) as z:
            for member in members:
                name = Path(member).name
                path = dest/name if name.endswith(".dll") else folder/"Licenses"/(key+"-"+name)
                path.write_bytes(z.read(member))
    shutil.copyfile(bundle.ROOT/"docs/GPU.md",folder/"GPU.md")
    for title, modes in [("Fast and six",["fast","six"]),("DeFormer",["quality"])]:
        lines = ["@echo off","setlocal DisableDelayedExpansion",
                 'if "%~1"=="" (echo Drag an audio file onto this script. & pause & exit /b 1)',
                 'set "MUSICUS_DML_MODES="',
                 'set "report=%TEMP%\\Musicus-'+modes[0]+'-%RANDOM%-%RANDOM%.txt"',
                 'echo Results will be saved in "%report%"',
                 'echo Musicus GPU benchmark > "%report%"',
                 'echo Verify GPU activity on the intended adapter. >> "%report%"',
                 r'"%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -Command "Get-CimInstance Win32_Processor | Select-Object -ExpandProperty Name; Get-CimInstance Win32_VideoController | Format-Table Name,DriverVersion -AutoSize" >> "%report%" 2>&1',
                 r'if exist "%SystemRoot%\System32\nvidia-smi.exe" "%SystemRoot%\System32\nvidia-smi.exe" --query-gpu=name,driver_version,memory.total --format=csv >> "%report%" 2>&1']
        for mode in modes:
            lines.extend([f"echo Testing {mode}. Please wait for both CPU and GPU runs.",
                          f'"%~dp0gpu-bench.exe" "%~f1" {mode} >> "%report%" 2>&1',
                          f'if "%ERRORLEVEL%"=="0" set "MUSICUS_DML_MODES=%MUSICUS_DML_MODES% {mode}"' ])
        lines.extend(['type "%report%"','echo Saved to "%report%"',
                      'if not defined MUSICUS_DML_MODES (echo No passing modes. & pause & exit /b 1)',
                      'echo Modes passing the sample check: %MUSICUS_DML_MODES%',
                      'choice /c YN /n /m "Open Musicus with DirectML for these modes in Boost? [Y/N] "',
                      'if not "%ERRORLEVEL%"=="1" exit /b 0',
                      'start "" "%~dp0Musicus Stem Separator.exe"'])
        (folder/("Test "+title+".cmd")).write_bytes(("\r\n".join(lines)+"\r\n").encode())

if __name__=="__main__":
    parser=argparse.ArgumentParser()
    parser.add_argument("--offline",action="store_true")
    parser.add_argument("--out",type=Path,required=True)
    args=parser.parse_args()
    target="x86_64-pc-windows-msvc" if sys.platform=="win32" else "x86_64-pc-windows-gnu"
    bundle.run(sys.executable,"scripts/bundle.py","win","--no-archive","--windows-target",target,
               "--out",str(args.out.resolve()),*(["--offline"] if args.offline else []))
    bundle.run("cargo","build","--release","--locked","--target",target,"--bin","gpu-bench","--features","portable")
    folder=args.out/"Stem-Separator"/"Windows"
    shutil.copyfile(bundle.TARGET/target/"release"/"gpu-bench.exe",folder/"gpu-bench.exe")
    add_trial(folder,args.offline)
    bundle.package_directory(folder,args.out/"Musicus-Windows-GPU-Trial.zip","Musicus GPU Trial")
