#!/usr/bin/env python3
"""Makes pim.gif, the animation at the top of the main page, from index.html.

Needs Playwright with Chromium, and ffmpeg:  python3 film.py
Only some moments, as PNG files in the current folder:  python3 film.py 0 3.2 7
The film begins and ends with the same picture, so it loops without a jump.
"""
import pathlib, subprocess, sys, tempfile
from playwright.sync_api import sync_playwright

HERE, FPS = pathlib.Path(__file__).resolve().parent, 20
with tempfile.TemporaryDirectory() as tmp, sync_playwright() as p:
    page = p.chromium.launch(args=["--allow-file-access-from-files"]).new_page(viewport={"width": 1200, "height": 600})
    page.goto((HERE / "index.html").as_uri())
    page.evaluate("ready()")
    for t in sys.argv[1:]:
        page.evaluate(f"draw({t})")
        page.screenshot(path=f"still-{t}.png")
    if not sys.argv[1:]:
        for i in range(round(page.evaluate("END") * FPS)):
            page.evaluate(f"draw({i / FPS})")
            page.screenshot(path=f"{tmp}/{i:04}.png")
        look = "split[a][b];[a]palettegen=stats_mode=full:max_colors=255[p];[b][p]paletteuse=dither=none:diff_mode=rectangle"
        subprocess.run(["ffmpeg", "-v", "error", "-y", "-framerate", str(FPS), "-i", f"{tmp}/%04d.png", "-vf", look, "-loop", "0", str(HERE / "pim.gif")], check=True)
        print("pim.gif", (HERE / "pim.gif").stat().st_size)
