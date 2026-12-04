"""Serve a marcam checkout the way :8000 is served: static files, every response marked
`Cache-Control: no-cache` so a browser always asks again (a 304 when unchanged) and never runs
stale JavaScript after an update (Mar's Ctrl+F5 still saw an old app).

    python scripts/serve.py [port] [directory] [--bind 127.0.0.1] [--isolated]

`--isolated`: the page cross-origin isolated (COOP/COEP headers), so it has SharedArrayBuffer:
a plan shared by the engine's workers in step (web/aheadpool.js). Without it the app plans on
one worker, as before.
"""

import functools
import http.server
import sys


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
