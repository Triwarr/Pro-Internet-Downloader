#!/usr/bin/env python3
"""Films header.html to docs/header.webp (needs playwright with Chromium, and ffmpeg).
render.py              the complete animation
render.py 1.5 6 12     only these moments, as still-<t>.png in the current folder"""
import pathlib, subprocess, sys
from playwright.sync_api import sync_playwright
HERE = pathlib.Path(__file__).resolve().parent
SECONDS, FPS = 18, 30
with sync_playwright() as p:
    browser = p.chromium.launch()
    page = browser.new_page(viewport={"width": 1280, "height": 640})
    page.goto(f"file://{HERE}/header.html")
    page.evaluate("document.fonts.ready")
    if sys.argv[1:]:
        for t in sys.argv[1:]:
            page.evaluate(f"draw({t})")
            page.screenshot(path=f"still-{t}.png")
    else:
        master = "/tmp/header.mp4"
        ff = subprocess.Popen(["ffmpeg", "-y", "-loglevel", "error", "-f", "image2pipe", "-c:v", "mjpeg", "-r", str(FPS), "-i", "-", "-c:v", "libx264", "-crf", "12",
                               "-preset", "veryfast", "-pix_fmt", "yuv444p", master], stdin=subprocess.PIPE)
        for i in range(SECONDS * FPS):
            page.evaluate(f"draw({i / FPS})")
            ff.stdin.write(page.screenshot(type="jpeg", quality=95))
        ff.stdin.close()
        assert ff.wait() == 0
        out = HERE.parent / "header.webp"
        subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-i", master, "-c:v", "libwebp_anim", "-loop", "0", "-quality", "92", "-compression_level", "4", str(out)], check=True)
        print(out, out.stat().st_size)
    browser.close()
