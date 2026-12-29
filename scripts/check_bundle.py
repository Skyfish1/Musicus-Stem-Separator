"""Verify the files and timing of a Universal Studio Bundle, without a DAW."""
import argparse
import json
import struct
from pathlib import Path
from xml.etree import ElementTree
from zipfile import ZipFile

from check_midi import read


def check(root):
    session = json.loads((root / "Session.json").read_text(encoding="utf8"))
    guide = (root / "Import Instructions.html").read_text(encoding="utf8")
    assert "DAWproject" in guide and "Ableton Live" in guide
    tracks = session["tracks"]
    assert len(tracks) == len(list((root / "Audio").glob("*.wav")))
    with ZipFile(root / session["dawproject"]) as archive:
        xml = ElementTree.fromstring(archive.read("project.xml"))
        assert float(xml.find("Transport/Tempo").get("value")) == session["bpm"]
        meter = xml.find("Transport/TimeSignature")
        assert f"{meter.get('numerator')}/{meter.get('denominator')}" == session["time_signature"]
        clips = xml.findall("./Arrangement/Lanes/Lanes/Clips/Clip")
        assert len(clips) == len(tracks)
        for track, clip in zip(tracks, clips):
            assert float(clip.get("time")) == track["start_frame"] == 0
            assert clip.get("name") == track["name"]
            wav = (root / track["audio"]).read_bytes()
            audio = clip.find("Audio")
            assert abs(float(audio.get("duration")) * 44100 - session["frames"]) < 0.01
            embedded = archive.read(audio.find("File").get("path"))
            assert len(embedded) == 44 + session["frames"] * 6
            if session["audio_format"] == "24-bit PCM":
                assert wav == embedded
            else:
                assert len(wav) == 56 + session["frames"] * 8
                assert struct.unpack_from("<HHI", wav, 20) == (3, 2, 44100)
    parts = [track for track in tracks if track["midi"]]
    if parts:
        full = read(root / session["midi"])
        assert abs(full["bpm"] - session["bpm"]) < 0.001
        assert full["meter"] == tuple(map(int, session["time_signature"].split("/")))
        assert abs(full["duration"] - session["duration_seconds"]) <= full["timebase"] * .51
        assert len(full["tracks"]) == len(parts)
        for track, part in zip(parts, full["tracks"]):
            single = read(root / track["midi"])
            assert single["tracks"] == [part]
            assert len(part[3]) == track["notes"]
            for key in ("duration", "bpm", "meter", "key"):
                assert single[key] == full[key]
    else:
        assert session["midi"] is None and not (root / "MIDI").exists()
    print(f"Verified {len(tracks)} aligned stems and {len(parts)} MIDI parts in {root.name}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("bundle", type=Path)
    check(parser.parse_args().bundle)
