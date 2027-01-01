"""Package a private build with explicit allowlists and no user state. Usage: python scripts/package.py EXE OUTDIR"""
from pathlib import Path
import hashlib, zipfile, sys, tomllib

root=Path(__file__).resolve().parents[1]
exe=Path(sys.argv[1]).resolve()
out=Path(sys.argv[2]).resolve(); out.mkdir(parents=True,exist_ok=True)
v=tomllib.loads((root/'Cargo.toml').read_text())['package']['version']
if exe.read_bytes()[:2]!=b'MZ': raise SystemExit('Expected an actual Windows PE executable')
def safe(path):
    x=Path(path)
    return not any(k.lower() in ('target','.wrangler','node_modules','.git','.env','__pycache__','library.json','sc-app.dpapi') for k in x.parts) and x.suffix.lower() not in ('.pem','.key','.dpapi','.pfx','.env','.pyc','.flac','.mp3','.wav')
def make(dest,files,prefix):
    with zipfile.ZipFile(dest,'w',zipfile.ZIP_DEFLATED,compresslevel=7) as z:
        sums=[]
        for name,data in sorted(files.items()):
            if not safe(name):raise ValueError(name)
            info=zipfile.ZipInfo(prefix+'/'+name,date_time=(2026,12,24,0,0,0));info.external_attr=0o644<<16;info.compress_type=zipfile.ZIP_DEFLATED
            if isinstance(data,Path): data=data.read_bytes()
            z.writestr(info,data);sums.append(hashlib.sha256(data).hexdigest()+'  '+name)
        info=zipfile.ZipInfo(prefix+'/MANIFEST.sha256',date_time=(2026,12,24,0,0,0));info.external_attr=0o644<<16;info.compress_type=zipfile.ZIP_DEFLATED
        z.writestr(info,'\n'.join(sums)+'\n')
    with zipfile.ZipFile(dest) as z:
        assert z.testzip() is None
        m=z.read(prefix+'/MANIFEST.sha256').decode().splitlines()
        for row in m:
            expected,name=row.split('  ',1)
            assert hashlib.sha256(z.read(prefix+'/'+name)).hexdigest()==expected
    print(dest.name, len(files), 'files;', hashlib.sha256(dest.read_bytes()).hexdigest())
files={n:root/n for n in ('LICENSE','Cargo.toml','Cargo.lock','README.md','PROJECT_MAP.md','CHANGELOG.md','discord-icon.png','build.rs')}
for d in ('src','docs','assets','scripts','server','tools/ui-check'):
    for path in (root/d).rglob('*'):
        rel=path.relative_to(root).as_posix()
        if path.is_file() and safe(rel):files[rel]=path
base='NullCloud_'+v
make(out/(base+'_Source.zip'),files,'NullCloud')
win={n:root/n for n in ('LICENSE','README.md','assets/rubik/OFL.txt','assets/rubik/README.md','assets/skins/README.md','docs/AUTH_ARCHITECTURE.md','CHANGELOG.md')}
win['NullCloud.exe']=exe
service=root/'service.json'
if service.is_file():
    import json
    address=json.loads(service.read_text())['server']
    if not address.startswith('https://'): raise SystemExit('service.json must hold an https address')
    win['service.json']=service; files['service.json']=service
else: print('NO service.json: friends cannot sign in with this package')
notes=root/'docs'/'THIRD_PARTY.txt'
if notes.is_file():win['docs/THIRD_PARTY.txt']=notes
make(out/(base+'_Windows_x64.zip'),win,'NullCloud-'+v)

