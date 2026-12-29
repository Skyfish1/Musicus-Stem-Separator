"""Independent, read-only structural and audio verification of an all-formats export."""
from pathlib import Path
from zipfile import ZipFile
from xml.etree import ElementTree as ET
import hashlib,plistlib,struct,sys,subprocess

def number(b,p,n=4):return int.from_bytes(b[p:p+n],'little')
def string(b,p):return b[p:p+number(b,p-2,2)].decode('utf-8')
def check(path):
    daw,=path.glob('*.dawproject')
    session,=path.glob('*.band')
    wav=sorted((path/'WAV').glob('*.wav'))
    n=len(wav)
    assert 1<=n<=12
    data=[]
    with ZipFile(daw) as archive:
        assert len(archive.namelist())==2+n
        for name in ['project','metadata']:
            document=archive.read(name+'.xml')
            xsd=Path('/private/tmp/musicus-'+('meta' if name=='metadata' else name)+'.xsd')
            if xsd.exists():
                subprocess.run(['xmllint','--noout','--schema',str(xsd),'-'],input=document,check=True)
        xml=ET.fromstring(archive.read("project.xml"))
        ids=[a.get('id') for a in xml.iter() if 'id' in a.attrib]
        assert len(set(ids))==len(ids)
        channels=xml.findall('./Structure/Track')[:-1]
        assert len(channels)==n
        tempo=float(xml.find('Transport/Tempo').get('value'))
        tracks=[t.get('name') for t in channels]
        for i,track in enumerate(channels):
            node=xml.find(f"./Arrangement/Lanes/Lanes[@track='{track.get('id')}']/Clips/Clip")
            assert node.get('name')==tracks[i] and float(node.get('time'))==0
            audio=node.find('Audio')
            p=audio.find('File').get('path')
            clean=archive.read(p)
            assert (wav[i].name==p.split('/')[1]) and (wav[i].read_bytes()==clean)
            assert clean[:4]==b'RIFF' and clean[8:12]==b'WAVE'
            assert struct.unpack_from('<HHIIHH',clean,20)==(1,2,44100,264600,6,24)
            assert number(clean,40)==len(clean)-44
            samples=(len(clean)-44)//6
            assert abs(float(audio.get('duration'))*44100-samples)<0.001
            assert abs(float(node.get('duration'))*60/tempo*44100-samples)<0.001
            data.append(hashlib.sha256(clean[44:]).digest())
    for item in session.rglob('*.plist'):plistlib.loads(item.read_bytes())
    folder=session/'Alternatives/000'
    meta=plistlib.loads((folder/'MetaData.plist').read_bytes())
    assert abs(meta['BeatsPerMinute']-tempo)<0.0001 and meta['NumberOfTracks']==n
    media=session/'Media'/meta['AudioFiles'][0]
    assert media.stat().st_size==4096+samples*n*6
    with media.open('rb') as f:
        header=f.read(4096)
        assert header[:4]==b'RIFF' and number(header,4)+8==media.stat().st_size
        assert header[4088:4092]==b'data' and number(header,4092)==samples*n*6
        x=(folder/'ProjectData').read_bytes()
        assert number(x,16,8)+24==len(x) and b'jucePluginState' not in x and b'Vial' not in x
        env={};refs={};regions={};channels={};p=24;playlist=None;end=None
        while p<len(x):
            size=36+number(x,p+28,8)
            v=x[p:p+size];p+=size
            tag,group,id,sub,idx=(v[:4],number(v,6),number(v,10),number(v,14),number(v,18))
            if tag==b'lFuA':
                assert v[46:46+number(v,44,2)*2].decode('utf-16le')==media.name
                assert number(v,468,8)==media.stat().st_size
                assert number(v,530,8)==samples*n and number(v,570)==n
            if tag==b'ivnE' and group==20:env[id]=v
            if tag==b'OCuA' and id==36 and number(v,40,2)==64:channels[sub]=v
            if tag==b'karT' and group==23 and id==4 and size>36:
                if number(v,36,2)==11:refs[idx]=number(v,44)
                else:assert idx==n and number(v,36,2)==3
            if tag==b'qSvE' and group==23 and id==4:playlist=v[36:-16]
            if tag==b'qeSM' and group==23 and id==4:
                ln=number(v,52,2)
                end=number(v,110+ln+ln%2,8)/2**32/960*60/tempo
            if tag==b'gRuA':
                assert number(v,len(v)-85)==sub and number(v,58,8)==samples
                regions[sub]=v
        assert p==len(x) and len(playlist)==n*80 and len(refs)==len(regions)==n
        assert samples/44100<=end+1e-7 and end<samples/44100+60/(tempo*960)+0.0001
        for i in range(n):
            rec=playlist[i*80:(i+1)*80]
            assert number(rec,8)==0 and number(rec,16)==refs[i] and number(rec,20,2)==i+1
            obj=env[refs[i]];region=regions[number(rec,40)]
            assert string(obj,196)==tracks[i]==string(region,112)
            channel=channels[i]
            assert channel[257:273]==obj[-16:] and channel[126]==0
            assert number(obj,196+(number(obj,194,2)+1)//2*2,2)==i+1
            f.seek(4096+number(region,42,8)*6)
            assert hashlib.sha256(f.read(samples*6)).digest()==data[i]
    print(path.name, n,'named tracks at',tempo,'BPM,',samples,'frames each. Audio identical in all three outputs.')
if __name__=='__main__':
    for arg in sys.argv[1:]:check(Path(arg))

