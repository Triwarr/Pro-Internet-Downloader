"""Finds the official update links in the previous official exe, so they need not be in the repository.

Each link is recognised by its length and SHA-256. The values are masked in the log and passed to
the next workflow steps through GITHUB_ENV. Usage: release_urls.py <official exe>
"""
import hashlib, os, re, sys

LINKS = {
    "PIM_VERSION_URL": (33, "6fd7c30a0cf6b4d00768d219d3715e779acd7ea8cf125ae33e3259b2893471fd"),
    "PIM_FALLBACK_VERSION_URL": (80, "f015c64365165486c9a58579c1d66aaacd5a125c2ca068045ca82a96867b2c46"),
    "PIM_DOWNLOAD_URL": (31, "714c0cae70aaf61f05f24b2627418b46982d363d931e595fd1a8824a2a3733ed"),
}
data = open(sys.argv[1], "rb").read()
starts = [m.start() for m in re.finditer(rb"https?://", data)]
if sys.argv[2:] == ["--check"]:
    # The new exe must contain the same links.
    out = None
else:
    out = open(os.environ["GITHUB_ENV"], "a", encoding="ascii", newline="\n")
for name, (length, digest) in LINKS.items():
    found = next((data[s:s + length] for s in starts if hashlib.sha256(data[s:s + length]).hexdigest() == digest), None)
    if found is None:
        sys.exit(f"{name}: not found in {sys.argv[1]}")
    if out:
        print(f"::add-mask::{found.decode('ascii')}")
        out.write(f"{name}={found.decode('ascii')}\n")
    print(f"{name}: OK")
