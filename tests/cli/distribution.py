"""Verify versioned CLI/source archives from scripts/release.py --output DIR.
The CLI binary is moved away from its build tree. Its embedded SDK is checked for
relative dependencies and the generated application is compiled independently.
"""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile

release=Path(sys.argv[1]).resolve()
for line in (release/'SHA256SUMS').read_text().splitlines():
    expected,name=line.split('  ',1)
    assert hashlib.sha256((release/name).read_bytes()).hexdigest()==expected
manifest=json.loads((release/'release.json').read_text())
with tempfile.TemporaryDirectory(prefix='rex-distribution-') as temporary:
    root=Path(temporary)
    archive=next(name for name in manifest['artifacts'] if not name.endswith('-source.tar.gz'))
    with tarfile.open(release/archive) as package:package.extractall(root,filter='data')
    cli=root/('rex.exe' if os.name=='nt' else 'rex')
    # Generate with an empty PATH. new must use neither the original checkout nor tools.
    subprocess.run([cli,'new','portable-app'],cwd=root,env={'PATH':''},check=True)
    app=root/'portable-app'
    text=(app/'Cargo.toml').read_text()
    assert 'vendor/rex/crates/rex' in text
    assert 'CARGO_MANIFEST_DIR' not in text
    subprocess.run([cli,'routes'],cwd=app,check=True,stdout=subprocess.DEVNULL)
    subprocess.run([cli,'check'],cwd=app,check=True)
    metadata=json.loads(subprocess.check_output(['cargo','metadata','--format-version','1'],cwd=app,text=True))
    for package in metadata['packages']:
        if package['name']=='rex' or package['name'].startswith('rex-'):
            assert Path(package['manifest_path']).resolve().is_relative_to((app/'vendor/rex').resolve()), package['manifest_path']
    # The source distribution includes every path dependency and build-time asset.
    source=next(name for name in manifest['artifacts'] if name.endswith('-source.tar.gz'))
    with tarfile.open(release/source) as package:package.extractall(root,filter='data')
    sdk=root/('rex-'+manifest['version'])
    subprocess.run(['cargo','check','-p','rex-cli','--locked','--offline'],cwd=sdk,check=True)
    print('PASS: archive checksums, relocated CLI, tool-free project generation, self-contained SDK native/WASM compilation and source distribution')
