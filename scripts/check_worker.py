"""Probe the packaged MIDI worker's pause handshake with a synthetic click.

The process starts at one inference thread. No audio device, input file, GUI
or model download is used. The optional DeFormer check only opens the model.
"""
from concurrent.futures import ThreadPoolExecutor, TimeoutError
from pathlib import Path
import argparse, json, os, struct, subprocess, tempfile, threading

def checked_read(stream, size):
    data=stream.read(size)
    if len(data)!=size:
        raise RuntimeError("The worker closed unexpectedly")
    return data

def check(exe, model):
    with tempfile.TemporaryDirectory(prefix="Musicus-Probe-") as base:
        env=os.environ.copy()
        env.update(MUSICUS_WORKER_THREADS="1",MUSICUS_AUDIO_TEMP=base,VECLIB_MAXIMUM_THREADS="1",
                   OPENBLAS_NUM_THREADS="1",OMP_NUM_THREADS="1")
        if model=="quality":exe=exe.with_name("musicus-deformer"+exe.suffix)
        child=subprocess.Popen([str(exe),"--musicus-worker",model],stdin=subprocess.PIPE,
                               stdout=subprocess.PIPE,env=env,cwd=base)
        timer=threading.Timer(90,child.kill)
        timer.daemon=True
        timer.start()
        try:
            stream=child.stdout
            def event():
                tag=checked_read(stream,4)
                if tag==b"FAIL":
                    size,=struct.unpack("<I",checked_read(stream,4))
                    raise ValueError(checked_read(stream,size).decode())
                return tag
            assert event()==b"OPEN"
            if model=="midi":
                def send(data):
                    child.stdin.write(data)
                    child.stdin.flush()
                n=22050
                samples=bytearray(n*4)
                for k in (55,5000,12000,16000):
                    struct.pack_into("<f",samples,4*k,.75)
                send(b"\x01"+struct.pack("<I",n)+samples)
                assert event()==b"STEP"
                first,=struct.unpack("<f",checked_read(stream,4))
                assert 0<first<1
                with ThreadPoolExecutor(max_workers=1) as pool:
                    next_event=pool.submit(event)
                    try:
                        next_event.result(timeout=0.5)
                    except TimeoutError:
                        pass
                    else:
                        raise AssertionError("Worker computed ahead during a pause")
                    send(b"+")
                    tag=next_event.result(timeout=60)
                while tag==b"STEP":
                    value,=struct.unpack("<f",checked_read(stream,4))
                    assert first<=value<=1
                    send(b"+")
                    tag=event()
                assert tag==b"DONE"
                size,=struct.unpack("<I",checked_read(stream,4))
                blob=json.loads(checked_read(stream,size))
                assert blob["route"]=="Drums"
                print("MIDI paused at a processing boundary, resumed and returned",blob["engine"])
            child.stdin.close()
            assert child.wait(timeout=20)==0
            print(model,"loaded and exited cleanly")
        finally:
            timer.cancel()
            if child.poll() is None:child.kill()
            child.wait()
            child.stdout.close()

if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("executable",type=Path)
    p.add_argument("--all",action="store_true",help="Also load each separation model without running it")
    opts=p.parse_args()
    for which in (["midi","fast","six","quality"] if opts.all else ["midi"]):
        check(opts.executable.resolve(),which)
