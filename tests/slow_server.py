"""Small local HTTP server with range support and a speed limit, for the tray smoke test."""
import hashlib, http.server, re, sys, time
DATA = b"".join(hashlib.sha256(str(i).encode()).digest() for i in range(625_000))  # 20 MB
RATE = 400_000  # bytes per second per connection

class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass
    def reply(self, body):
        start, end, code = 0, len(DATA) - 1, 200
        match = re.match(r"bytes=(\d+)-(\d*)", self.headers.get("Range") or "")
        if match:
            start, code = int(match[1]), 206
            end = int(match[2]) if match[2] else end
        self.send_response(code)
        self.send_header("Accept-Ranges", "bytes")
        self.send_header("Content-Length", str(end - start + 1))
        if code == 206:
            self.send_header("Content-Range", f"bytes {start}-{end}/{len(DATA)}")
        self.end_headers()
        try:
            while body and start <= end:
                chunk = DATA[start:min(start + 32768, end + 1)]
                self.wfile.write(chunk)
                start += len(chunk)
                time.sleep(len(chunk) / RATE)
        except OSError:
            pass
    def do_GET(self):
        self.reply(True)
    def do_HEAD(self):
        self.reply(False)

if __name__ == "__main__":
    if sys.argv[1:] == ["--sha256"]:
        print(hashlib.sha256(DATA).hexdigest())
    else:
        http.server.ThreadingHTTPServer(("127.0.0.1", 8765), Handler).serve_forever()
