# Signed releases

The app only installs an update when `SHA256SUMS.txt` of that release has a valid Ed25519 signature.
The private key is not on GitHub and never belongs there; `public-key.pem` is the other half, which
is also built into the app (`UPDATE_KEY` in `app/src/update.rs`).

After the "Release" workflow has built and tested a version:

1. Copy the list of checksums from the "checksums" job (or download the artifact) to `SHA256SUMS.txt`.
2. Sign it on the computer that has the key: `./sign.sh SHA256SUMS.txt`, or
   `openssl pkeyutl -sign -rawin -inkey private-key.pem -in SHA256SUMS.txt | base64 -w0 > SHA256SUMS.txt.sig`
3. Add `<version>/SHA256SUMS.txt`, `<version>/SHA256SUMS.txt.sig` and `<version>/RUN` (the number of
   the workflow run) to this folder and push to `main`. The "Publish" workflow does the rest.

Check a download yourself:

```sh
base64 -d SHA256SUMS.txt.sig > sig
openssl pkeyutl -verify -rawin -pubin -inkey public-key.pem -in SHA256SUMS.txt -sigfile sig
sha256sum -c --ignore-missing SHA256SUMS.txt
```
