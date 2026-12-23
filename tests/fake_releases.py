"""Fake GitHub releases list for update tests, with a patch to version 9.9.9 (or the given one).

Usage: fake_releases.py <app exe> <name in the zip> <port> [good|bad] [version]
The patch is the given app with a few bytes added at the end, so it still runs. The list also has
a release for the other system, a draft and a pre-release, which must all be ignored.
macOS: give the finished patch zip instead of the app, and macos-<cpu> instead of the name.
`bad` makes the listed checksum wrong. Prints the SHA-256 of the patched app.
"""
import hashlib, http.server, io, json, sys, zipfile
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
sha = hashlib.sha256(patch).hexdigest() if sys.argv[4:5] != ["bad"] else "0" * 64

def release(tag, **extra):
    asset = {"name": f"ProInternetManager-{tag}-{name}-patch.zip" if mac else f"ProInternetManager-{tag}-patch.zip", "state": "uploaded", "size": len(patch),
             "digest": f"sha256:{sha}", "browser_download_url": f"http://127.0.0.1:{port}/patch.zip"}
    return {"tag_name": tag, "html_url": f"http://127.0.0.1:{port}/patchnotes.txt", "draft": False, "prerelease": False, "assets": [asset], **extra}

mine, other = ("-macos", "-linux") if mac else ("-linux", "") if linux else ("", "-linux")
body = json.dumps([release("v99.0.0" + other), release("v98.0.0" + mine, draft=True), release("v97.0.0" + mine, prerelease=True),
                   release("v96.0.0" + mine, assets=[]), release("v0.0.1" + mine), release(f"v{version}" + mine)]).encode()

class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass
    def do_GET(self):
        data, kind = (patch, "application/zip") if self.path == "/patch.zip" else (body, "application/json")
        if self.path == "/patchnotes.txt":
            data, kind = f"Version {version}\n- Test note of the new version\n\nVersion 0.0.1\n- Old\n".encode(), "text/plain"
        self.send_response(200)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

print(digest, flush=True)
http.server.ThreadingHTTPServer(("127.0.0.1", port), Handler).serve_forever()
