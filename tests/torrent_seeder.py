#!/usr/bin/env python3
"""Shares a sample torrent on 127.0.0.1 with libtorrent (the engine of qBittorrent), for tests.

torrent_seeder.py <folder> <port>   writes sample.torrent and magnet.txt in the folder, then shares until it is stopped.
Needs: pip install libtorrent
"""
import os, pathlib, sys, time
import libtorrent as lt

folder, port = pathlib.Path(sys.argv[1]).resolve(), int(sys.argv[2])
(folder / "Sample pack/sub").mkdir(parents=True, exist_ok=True)
for name, size in {"one.bin": 40_000_000, "two.bin": 9_000_000, "sub/three.txt": 1234}.items():
    (folder / "Sample pack" / name).write_bytes(os.urandom(size))
files = lt.file_storage()
lt.add_files(files, str(folder / "Sample pack"))
torrent = lt.create_torrent(files, 262144, lt.create_torrent.v1_only)
lt.set_piece_hashes(torrent, str(folder))
(folder / "sample.torrent").write_bytes(lt.bencode(torrent.generate()))
info = lt.torrent_info(str(folder / "sample.torrent"))
(folder / "magnet.txt").write_text(f"magnet:?xt=urn:btih:{info.info_hashes().v1}&dn=Sample+pack")
session = lt.session({"listen_interfaces": f"127.0.0.1:{port}", "enable_dht": False, "enable_lsd": False, "enable_upnp": False, "enable_natpmp": False, "allow_multiple_connections_per_ip": True})
handle = session.add_torrent({"ti": info, "save_path": str(folder), "flags": lt.torrent_flags.seed_mode})
while True:
    status = handle.status()
    print(status.state, "peers", status.num_peers, "uploaded", status.total_payload_upload, flush=True)
    time.sleep(1)
