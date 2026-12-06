#!/usr/bin/env python3
"""Refresh/check the CLI's self-contained, versioned source SDK and starter snapshot."""
import argparse
import json
from pathlib import Path
import re

root=Path(__file__).resolve().parents[1]
parser=argparse.ArgumentParser()
parser.add_argument('--check',action='store_true')
args=parser.parse_args()
files=[]
manifest=(root/'Cargo.toml').read_text()
manifest=re.sub(r'members = \[[^\n]+\]', 'members = ["crates/*"]', manifest, count=1)
files.append(('Cargo.toml',manifest))
files.append(('Cargo.lock',(root/'Cargo.lock').read_text()))
for crate in sorted((root/'crates').iterdir()):
    if not crate.is_dir() or crate.name=='rex-cli':continue
    for file in sorted(crate.rglob('*')):
        if file.is_file() and file.suffix in ('.rs','.toml') and 'target' not in file.relative_to(crate).parts:
            contents=file.read_text()
            if file.name=='Cargo.toml':contents=contents.replace('[package]','[package]\nworkspace = \"../..\"',1)
            files.append((file.relative_to(root).as_posix(),contents))
template=[]
source=root/'examples/multipage'
for file in sorted(source.rglob('*')):
    if not file.is_file() or file.suffix not in ('.rs','.css','.html'):continue
    relative=file.relative_to(source)
    if len(relative.parts)==1 or relative.parts[0]=='src':template.append((relative.as_posix(),file.read_text()))
for name,contents in [('sdk.json',files),('template.json',template)]:
    target=root/'crates/rex-cli/assets'/name
    serialized=json.dumps(sorted(contents),ensure_ascii=False,separators=(',',':'))+'\n'
    if args.check:
        if not target.exists() or target.read_text()!=serialized:raise SystemExit(f'{target.name} is stale; run python3 scripts/package-sdk.py')
    else:target.write_text(serialized)
print('CLI SDK/starter snapshots '+('verified' if args.check else 'updated'))
