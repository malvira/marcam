"""Serve a marcam checkout the way :8000 is served: static files, every response marked
`Cache-Control: no-cache` so a browser always asks again (a 304 when unchanged) and never runs
stale JavaScript after an update (Mar's Ctrl+F5 still saw an old app).

    python scripts/serve.py [port] [directory] [--bind 127.0.0.1] [--isolated]

`--isolated`: the page cross-origin isolated (COOP/COEP headers), so it has SharedArrayBuffer:
a plan shared by the engine's workers in step (web/aheadpool.js). Without it the app plans on
one worker, as before.

WebAssembly modules go gzip-compressed to a browser that takes it (the STEP module 28 MB is about
7 MB sent, the SolidCraft design module 96 MB about 25 MB): compressed once per file version, kept
in memory, and a 304 when the browser already has that version.
"""

import functools
import gzip
import http.server
import os
import subprocess
import sys
import time


class Server(http.server.ThreadingHTTPServer):
    # (Python's backlog of 5: a burst of connections, a page and its workers starting, had some
    # reset, and a script or the engine's file lost)
    request_queue_size = 256
    daemon_threads = True


class NoCache(http.server.SimpleHTTPRequestHandler):
    # (connections kept and used again, as a browser expects)
    protocol_version = "HTTP/1.1"
    timeout = 60

    isolated = False

    def end_headers(self):
        self.send_header("Cache-Control", "no-cache")
        if self.isolated:
            self.send_header("Cross-Origin-Opener-Policy", "same-origin")
            self.send_header("Cross-Origin-Embedder-Policy", "require-corp")
            self.send_header("Cross-Origin-Resource-Policy", "same-origin")
        super().end_headers()

    def log_message(self, *args):
        pass

    def do_GET(self):
        # (Mar: the release in the app's corner) what this checkout is, as git describes it: its
        # tag, or the tag before and the commits since (v1.1.3-2-gabc1234), or the commit alone
        if self.path.split("?")[0] == "/web/version.txt":
            body = describe(self.directory).encode()
            self.send_response(200)
            self.send_header("Content-Type", "text/plain; charset=utf-8")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        if self.path.split("?")[0].endswith(".wasm") and "gzip" in self.headers.get("Accept-Encoding", ""):
            if self.send_gzipped():
                return
        super().do_GET()

    def send_gzipped(self):
        """A .wasm gzip-compressed: True when answered, False to answer it plainly."""
        path = self.translate_path(self.path)
        try:
            st = os.stat(path)
        except OSError:
            return False
        tag = f'"{st.st_mtime_ns:x}-{st.st_size:x}-gz"'
        if self.headers.get("If-None-Match") == tag:
            self.send_response(304)
            self.send_header("ETag", tag)
            self.send_header("Content-Length", "0")
            self.end_headers()
            return True
        body = _gzipped(path, tag)
        if body is None:
            return False
        self.send_response(200)
        self.send_header("Content-Type", "application/wasm")
        self.send_header("Content-Encoding", "gzip")
        self.send_header("Vary", "Accept-Encoding")
        self.send_header("ETag", tag)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)
        return True


_gz = {}
_gz_lock = __import__("threading").Lock()


def _gzipped(path, tag):
    """`path` gzip-compressed (level 6), kept for its version `tag`; None when it cannot be read."""
    with _gz_lock:
        got = _gz.get(path)
        if got and got[0] == tag:
            return got[1]
        try:
            with open(path, "rb") as f:
                body = gzip.compress(f.read(), 6, mtime=0)
        except OSError:
            return None
        _gz[path] = (tag, body)
        return body


_described = {}


def describe(root):
    """`git describe --tags --always` of `root`, asked again at most every 5 s (a deploy or a tag
    shows within seconds); empty where it is not a git checkout."""
    now = time.monotonic()
    got = _described.get(root)
    if got and now - got[0] < 5:
        return got[1]
    try:
        out = subprocess.run(["git", "-C", root, "describe", "--tags", "--always"], capture_output=True, text=True, timeout=5).stdout.strip()
    except Exception:
        out = ""
    _described[root] = (now, out)
    return out


NoCache.extensions_map = {**NoCache.extensions_map, ".js": "text/javascript", ".mjs": "text/javascript", ".wasm": "application/wasm"}


def main():
    argv = sys.argv[1:]
    bind = "127.0.0.1"
    if "--bind" in argv:
        k = argv.index("--bind")
        bind = argv[k + 1]
        del argv[k : k + 2]
    if "--isolated" in argv:
        argv.remove("--isolated")
        NoCache.isolated = True
    port = int(argv[0]) if argv else 8000
    root = argv[1] if len(argv) > 1 else "."
    handler = functools.partial(NoCache, directory=root)
    with Server((bind, port), handler) as httpd:
        httpd.serve_forever()


if __name__ == "__main__":
    main()
