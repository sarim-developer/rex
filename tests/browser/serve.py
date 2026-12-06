"""Test-only static host with HTML navigation fallback; this is not rex-server."""
import argparse
import functools
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import urlsplit

class Handler(SimpleHTTPRequestHandler):
    def do_GET(self):
        path = Path(self.translate_path(urlsplit(self.path).path))
        if "text/html" in self.headers.get("Accept", "") and not path.is_file():
            self.path = "/index.html"
        super().do_GET()

    def log_message(self, *_args):
        pass

class Server(ThreadingHTTPServer):
    # Several fresh browser contexts preload CSS/JS/WASM simultaneously.
    request_queue_size = 128
    daemon_threads = True

if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--directory", required=True)
    parser.add_argument("--port", type=int, required=True)
    args = parser.parse_args()
    handler = functools.partial(Handler, directory=args.directory)
    Server(("127.0.0.1", args.port), handler).serve_forever()
