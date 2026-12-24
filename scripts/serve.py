"""Serve a marcam checkout the way :8000 is served: static files, every response marked
`Cache-Control: no-cache` so a browser always asks again (a 304 when unchanged) and never runs
stale JavaScript after an update (Mar's Ctrl+F5 still saw an old app).

    python scripts/serve.py [port] [directory] [--bind 127.0.0.1] [--isolated]
                         [--cert cert.pem --key key.pem]

`--isolated`: the page cross-origin isolated (COOP/COEP headers), so it has SharedArrayBuffer:
a plan shared by the engine's workers in step (web/aheadpool.js). Without it the app plans on
one worker, as before.

`--cert`, `--key`: serve over HTTPS (docs/release.md, "Installing the app").
"""

import functools
import http.server
import os
import re
import ssl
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
        # the service worker, stamped with the release: a new deploy is a new worker (web/sw.js)
        if self.path.split("?")[0] == "/web/sw.js":
            try:
                with open(os.path.join(self.directory, "web", "sw.js"), "rb") as f:
                    body = f.read().replace(b"__BUILD__", re.sub(r"[^\w.+-]", "", describe(self.directory)).encode() or b"__BUILD__", 1)
            except OSError:
                self.send_error(404)
                return
            self.send_response(200)
            self.send_header("Content-Type", "text/javascript")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        super().do_GET()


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


NoCache.extensions_map = {**NoCache.extensions_map, ".js": "text/javascript", ".mjs": "text/javascript", ".wasm": "application/wasm", ".webmanifest": "application/manifest+json"}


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
    # (HTTPS, for a page that is not on localhost to be a secure context: installable, with a worker)
    #   --cert FILE --key FILE      serve over TLS; both or neither
    opts = {}
    for name in ("--cert", "--key"):
        if name in argv:
            k = argv.index(name)
            opts[name] = argv[k + 1]
            del argv[k : k + 2]
    if len(opts) == 1:
        sys.exit("serve.py: --cert and --key go together")
    port = int(argv[0]) if argv else 8000
    root = argv[1] if len(argv) > 1 else "."
    handler = functools.partial(NoCache, directory=root)
    with Server((bind, port), handler) as httpd:
        if opts:
            ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
            ctx.load_cert_chain(opts["--cert"], opts["--key"])
            # (the handshake waits for the connection's own thread: a client that stalls blocks no one)
            httpd.socket = ctx.wrap_socket(httpd.socket, server_side=True, do_handshake_on_connect=False)
        httpd.serve_forever()


if __name__ == "__main__":
    main()
