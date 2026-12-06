"""Full milestone 8 CLI/deployment acceptance. Requires Cargo, Trunk, wasm-bindgen,
Node, Python and Playwright Chromium. Uses disposable projects and ports 3090-3093.
Run after cargo build -p rex-cli. Set REX_TEST_BROWSER for an existing Chromium.
"""
import hashlib
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import tempfile
import time
import urllib.error
import urllib.request

repo = Path(__file__).resolve().parents[2]
cli = Path(os.environ.get('REX_CLI', repo / 'target/debug/rex')).resolve()

def wait_ready(process, port):
    for _ in range(120):
        assert process.poll() is None, f'server exited early: {process.returncode}'
        try:
            with urllib.request.urlopen(f'http://127.0.0.1:{port}/', timeout=1) as response:
                if response.status == 200:
                    return
        except (OSError, urllib.error.URLError):
            pass
        time.sleep(0.5)
    raise AssertionError('server did not become ready')

def stop(process):
    if process.poll() is None:
        process.send_signal(signal.SIGTERM)
        try:
            assert process.wait(timeout=15) == 0, 'server must exit cleanly on SIGTERM'
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()
            raise

with tempfile.TemporaryDirectory(prefix='rex-production-acceptance-') as temporary:
    root = Path(temporary)
    subprocess.run([cli, 'new', 'production-app'], cwd=root, check=True)
    app = root / 'production-app'
    env = os.environ.copy()
    env['REX_CLI_APP'] = str(app)
    env['REX_CLI'] = str(cli)
    def run(*args, **kwargs):
        return subprocess.run(args, cwd=app, env=env, check=True, **kwargs)
    run(cli, 'doctor')
    routes = run(cli, 'routes', capture_output=True, text=True)
    assert len(json.loads(routes.stdout)) == 13
    run(cli, 'check')
    public = app / 'public/images'
    public.mkdir(parents=True)
    (public / 'proof.txt').write_text('REX public asset')
    with (root / 'dev.log').open('w') as log:
        dev = subprocess.Popen([cli, 'dev', '--port', '3090'], cwd=app, env=env, stdout=log, stderr=log)
        try:
            wait_ready(dev, 3090)
            run('node', repo / 'tests/cli/live.cjs')
            blocked = subprocess.run([cli,'clean'],cwd=app,env=env,capture_output=True,text=True)
            assert blocked.returncode != 0 and 'cannot acquire' in blocked.stderr
        finally:
            try:
                stop(dev)
            finally:
                print((root / 'dev.log').read_text()[-1800:])
    assert not (app / '.rex-cli.lock').exists()
    run(cli, 'build')
    manifest = json.loads((app / 'dist/build.json').read_text())
    assert manifest['schema'] == 1 and manifest['profile'] == 'release'
    for entry in manifest['files']:
        content = (app / 'dist' / entry['path']).read_bytes()
        assert len(content) == entry['bytes']
        assert hashlib.sha256(content).hexdigest() == entry['sha256']
    # A same-size corruption must fail startup before any listener is launched.
    proof = app / 'dist/public/images/proof.txt'
    original = proof.read_bytes()
    proof.write_bytes(b'X' * len(original))
    rejected = subprocess.run([cli,'start','--port','3092'],cwd=app,env=env,capture_output=True,text=True)
    assert rejected.returncode != 0 and 'integrity check failed' in rejected.stderr
    proof.write_bytes(original)
    with (root / 'production.log').open('w') as log:
        server = subprocess.Popen([cli,'start','--host','0.0.0.0','--port','3092'],cwd=app,env=env,stdout=log,stderr=log)
        try:
            wait_ready(server,3092)
            run('node',repo / 'tests/cli/production.cjs')
        finally:
            stop(server)
    # Copy the whole build to a new deployment directory. No tool executables in PATH;
    # cwd does not contain Cargo.toml, source files, node_modules, or framework code.
    deployed = root / 'deployed'
    shutil.copytree(app / 'dist',deployed)
    runtime_env = {'PATH':'','PORT':'3093','REX_HOST':'127.0.0.1'}
    with (root / 'standalone.log').open('w') as log:
        standalone = subprocess.Popen([deployed / 'server/application'],cwd=root,env=runtime_env,stdout=log,stderr=log)
        try:
            wait_ready(standalone,3093)
            with urllib.request.urlopen('http://127.0.0.1:3093/dashboard?initial=9') as response:
                assert b'__rex_state' in response.read()
            run('node',repo / 'tests/cli/standalone.cjs')
            if os.environ.get('REX_BENCH_OUTPUT'):
                run('python3',repo / 'tests/production/http_benchmark.py','--url','http://127.0.0.1:3093/dashboard?initial=7','--output',os.environ['REX_BENCH_OUTPUT'])
        finally:
            stop(standalone)
    run('python3',repo / 'tests/cli/lifecycle.py')
    print('PASS: complete CLI workflow, artifact SHA-256 validation/tamper rejection, graceful SIGTERM, relocated tool-free native deployment and lifecycle safety')
