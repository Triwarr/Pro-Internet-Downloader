"""Fake GitHub releases list for update tests, with a patch to version 9.9.9 (or the given one).

Usage: fake_releases.py <app exe> <name in the zip> <port> [good|bad] [version]
The patch is the given app with a few bytes added at the end, so it still runs. The list also has
an old release with a tag for one system, a draft and a pre-release, which must all be ignored.
macOS: give the finished patch zip instead of the app, and macos-<cpu> instead of the name.
`bad` makes the listed checksum wrong, `forged` signs with another key, `unsigned` leaves the
signature out. Prints the SHA-256 of the patched app. `fake_releases.py --key` prints the public
test key for `--test-update-key=`.
"""
import base64
import hashlib, http.server, io, json, sys, zipfile
# Ed25519 in plain Python (RFC 8032), only for these tests: works on every runner.
Q = 2**255 - 19
D = -121665 * pow(121666, Q - 2, Q) % Q
L = 2**252 + 27742317777372353535851937790883648493
def add(a, b):
    x1, y1, x2, y2 = *a, *b
    k = D * x1 * x2 * y1 * y2 % Q
    return (x1 * y2 + x2 * y1) * pow(1 + k, Q - 2, Q) % Q, (y1 * y2 + x1 * x2) * pow(1 - k, Q - 2, Q) % Q
def times(n, p=(15112221349535400772501151409588531511454012693041857206046113283949847762202, 4 * pow(5, Q - 2, Q) % Q)):
    r = (0, 1)
    while n:
        if n & 1: r = add(r, p)
        p, n = add(p, p), n >> 1
    return r
def pack(p): return (p[1] | (p[0] & 1) << 255).to_bytes(32, "little")
def number(*parts): return int.from_bytes(hashlib.sha512(b"".join(parts)).digest(), "little")
def keys(seed):
    h = hashlib.sha512(seed).digest()
    a = int.from_bytes(h[:32], "little") & (2**254 - 8) | 2**254
    return a, h[32:], pack(times(a))
def sign(seed, message):
    a, prefix, public = keys(seed)
    r = number(prefix, message) % L
    first = pack(times(r))
    return first + ((r + number(first, public, message) * a) % L).to_bytes(32, "little")
SEED = b"PIM test key, not a secret at al"
if sys.argv[1:] == ["--key"]:
    print(keys(SEED)[2].hex()); sys.exit()

mode = sys.argv[4] if len(sys.argv) > 4 else "good"
exe, name, port = sys.argv[1], sys.argv[2], int(sys.argv[3])
version = sys.argv[5] if len(sys.argv) > 5 else "9.9.9"
mac = name.startswith("macos-")
linux = not mac and not name.endswith(".exe")
app = open(exe, "rb").read() + b"PIM-UPDATE-TEST"
digest = hashlib.sha256(app).hexdigest()
buf = io.BytesIO()
with zipfile.ZipFile(buf, "w", zipfile.ZIP_DEFLATED) as z:
    z.writestr("pim-patch.json", json.dumps({"product": "Pro Internet Manager", "version": version, "from": "", "files": [
        {"path": name, "role": "main", "size": len(app), "sha256": digest}]}))
    z.writestr(name, app)
patch = open(exe, "rb").read() if mac else buf.getvalue()
sha = hashlib.sha256(patch).hexdigest() if mode != "bad" else "0" * 64

def release(tag, **extra):
    end = f"{name}-update" if mac else "linux-x86_64-update" if linux else "patch"
    asset = {"name": f"ProInternetManager-{tag.lstrip('v')}-{end}.zip", "state": "uploaded", "size": len(patch),
             "digest": f"sha256:{sha}", "browser_download_url": f"http://127.0.0.1:{port}/patch.zip"}
    signed = [] if mode == "unsigned" else [{"name": n, "state": "uploaded", "browser_download_url": f"http://127.0.0.1:{port}/{tag}/{n}"} for n in ("SHA256SUMS.txt", "SHA256SUMS.txt.sig")]
    return {"tag_name": tag, "html_url": f"http://127.0.0.1:{port}/patchnotes.txt", "draft": False, "prerelease": False, "assets": [asset, *signed], **extra}

old = "-macos" if mac else "-linux"
body = json.dumps([release("v99.0.0" + old), release("v98.0.0", draft=True), release("v97.0.0", prerelease=True),
                   release("v96.0.0", assets=[]), release("v0.0.1"), release(f"v{version}")]).encode()

class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass
    def do_GET(self):
        data, kind = (patch, "application/zip") if self.path == "/patch.zip" else (body, "application/json")
        if self.path == "/patchnotes.txt":
            data, kind = f"Version {version}\n- Test note of the new version\n\nVersion 0.0.1\n- Old\n".encode(), "text/plain"
        if "/SHA256SUMS.txt" in self.path:
            tag = self.path.split("/")[1]
            end = f"{name}-update" if mac else "linux-x86_64-update" if linux else "patch"
            data = f"{hashlib.sha256(patch).hexdigest()}  ProInternetManager-{tag.lstrip('v')}-{end}.zip\n".encode()
            if self.path.endswith(".sig"):
                data = base64.b64encode(sign(b"another key that is not trusted!" if mode == "forged" else SEED, data))
        self.send_response(200)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

print(digest, flush=True)
http.server.ThreadingHTTPServer(("127.0.0.1", port), Handler).serve_forever()
