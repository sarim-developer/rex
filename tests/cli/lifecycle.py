"""Destructive acceptance for a disposable scaffold with a completed production build.
Set REX_CLI_APP and REX_CLI (absolute executable). Stop rex dev/start first.
Restores dist from a private temporary backup after exercising clean.
"""
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

app = Path(os.environ['REX_CLI_APP']).resolve()
cli = os.environ['REX_CLI']
assert (app / 'dist/.rex-owned').is_file()
assert not (app / '.rex-cli.lock').exists(), 'stop the running CLI first'
page = app / 'src/app/page.rs'
original = page.read_text()
executable = app / 'dist/server/application'
before = hashlib.sha256(executable.read_bytes()).hexdigest()
try:
    page.write_text('intentionally invalid rust')
    result = subprocess.run([cli, 'build'], cwd=app, capture_output=True, text=True)
    assert result.returncode != 0
    assert hashlib.sha256(executable.read_bytes()).hexdigest() == before
finally:
    page.write_text(original)
print('PASS: failed production build retains previous executable')
with tempfile.TemporaryDirectory(prefix='rex-cli-production-backup-') as temporary:
    backup = Path(temporary) / 'dist'
    shutil.copytree(app / 'dist', backup)
    try:
        subprocess.run([cli, 'clean'], cwd=app, check=True)
        assert not (app / 'dist').exists()
        assert not (app / '.rex').exists()
        assert (app / 'target').is_dir(), 'Cargo incremental cache must survive clean'
        (app / 'dist').mkdir()
        (app / 'dist/user.txt').write_text('preserve')
        result = subprocess.run([cli, 'clean'], cwd=app, capture_output=True, text=True)
        assert result.returncode != 0
        assert (app / 'dist/user.txt').read_text() == 'preserve'
        (app / 'dist/user.txt').unlink()
        (app / 'dist').rmdir()
    finally:
        if not (app / 'dist').exists():
            shutil.copytree(backup, app / 'dist')
print('PASS: clean removes owned outputs, preserves Cargo cache and rejects unmanaged files')
