"""Patch for the built-in updater: the app itself, the browser extension, the version and the signature.
Usage: make-patch.py <app> <version> <zip>. Paths in the patch start at Contents."""
import hashlib, json, os, sys, zipfile
app, version, out = sys.argv[1:]
files = [("MacOS/pro-internet-manager", "main"), ("Info.plist", "file"), ("_CodeSignature/CodeResources", "file")]
extension = "Resources/chromium-extension"
files += [(f"{extension}/{name}", "file") for name in sorted(os.listdir(os.path.join(app, "Contents", extension)))
          if os.path.isfile(os.path.join(app, "Contents", extension, name))]
data = {path: open(os.path.join(app, "Contents", path), "rb").read() for path, _ in files}
manifest = {"product": "Pro Internet Manager", "version": version, "from": "", "files": [
    {"path": path, "role": role, "size": len(data[path]), "sha256": hashlib.sha256(data[path]).hexdigest()} for path, role in files]}
with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
    z.writestr("pim-patch.json", json.dumps(manifest, indent=2))
    for path, _ in files:
        z.writestr(path, data[path])
