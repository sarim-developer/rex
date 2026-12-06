"""Acceptance host for exported files. No SSR request renderer is running here."""
import functools
from http.server import SimpleHTTPRequestHandler
from pathlib import Path
import subprocess
import tempfile
from urllib.parse import urlsplit
from serve import Server

class Handler(SimpleHTTPRequestHandler):
    def do_GET(self):
        path = Path(self.translate_path(urlsplit(self.path).path))
        if path.is_dir() and (path / "index.html").is_file():
            self.path = urlsplit(self.path).path.rstrip("/") + "/index.html"
        super().do_GET()

    def log_message(self, *_args):
        pass

if __name__ == "__main__":
    root = Path(__file__).resolve().parents[2]
    with tempfile.TemporaryDirectory(prefix="rex-ssg-acceptance-") as temporary:
        output = Path(temporary) / "site"
        subprocess.run(["cargo", "run", "--offline", "-p", "multipage", "--", "--ssg", str(root / "dist/ssr"), str(output)], cwd=root, check=True)
        Server(("127.0.0.1", 8083), functools.partial(Handler, directory=str(output))).serve_forever()
