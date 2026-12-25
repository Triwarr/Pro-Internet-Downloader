`librqbit-tracker-comms` 9.1.0 (Apache-2.0, https://github.com/ikatson/rqbit) with one change in
`src/tracker_comms_udp.rs`: it falls back to IPv4 when the computer has no IPv6. Without it the
torrent engine does not start there. Remove this folder and `[patch.crates-io]` in `Cargo.toml`
when a newer version of the crate does this itself.
