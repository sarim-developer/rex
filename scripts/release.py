#!/usr/bin/env python3
"""Build versioned host CLI and source-SDK archives with SHA-256 checksums.
No publishing, upload or remote credentials are involved.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import subprocess
import tarfile
import tomllib

root=Path(__file__).resolve().parents[1]
parser=argparse.ArgumentParser()
parser.add_argument('--output',required=True,help='new output directory')
args=parser.parse_args()
output=Path(args.output).resolve()
if output.exists():raise SystemExit('release output must be a new directory')
subprocess.run(['python3',str(root/'scripts/package-sdk.py'),'--check'],check=True)
subprocess.run(['cargo','build','-p','rex-cli','--release','--locked'],cwd=root,check=True)
version=tomllib.loads((root/'Cargo.toml').read_text())['workspace']['package']['version']
output.mkdir(parents=True)
name=f'rex-{version}-{platform.system().lower()}-{platform.machine().lower()}'
binary=root/'target/release'/('rex.exe' if os.name=='nt' else 'rex')
with tarfile.open(output/f'{name}.tar.gz','w:gz') as archive:
    archive.add(binary,arcname=binary.name)
source=output/f'rex-{version}-source.tar.gz'
ignore={'target','node_modules','dist','.rex','.git','__pycache__','test-results','playwright-report'}
with tarfile.open(source,'w:gz') as archive:
    for prefix in ('Cargo.toml','Cargo.lock','rust-toolchain.toml','README.md','.gitignore','package.json','package-lock.json','playwright.config.cjs','crates','examples','docs','scripts','tests','deploy','.github'):
        base=root/prefix
        candidates=sorted(base.rglob('*')) if base.is_dir() else [base]
        for path in candidates:
            if not path.is_file() or path.is_symlink() or ignore.intersection(path.relative_to(root).parts):continue
            archive.add(path,arcname=f'rex-{version}/{path.relative_to(root).as_posix()}',recursive=False)
checksums=[]
for archive in sorted(output.glob('*.tar.gz')):
    checksums.append(f'{hashlib.sha256(archive.read_bytes()).hexdigest()}  {archive.name}')
(output/'SHA256SUMS').write_text('\n'.join(checksums)+'\n')
(output/'release.json').write_text(json.dumps({'version':version,'system':platform.system(),'machine':platform.machine(),'artifacts':[p.name for p in sorted(output.glob('*.tar.gz'))],'unsigned':True},indent=2)+'\n')
print(output)
print('\n'.join(checksums))
