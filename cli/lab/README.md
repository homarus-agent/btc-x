# lab

Educational Bitcoin experiments. None of this is production tooling.

The demos will not meaningfully increase your odds of finding a match. The
private key space is 2^256; even at billions of guesses per second, the
expected time to find one specific key exceeds the age of the universe by many
orders of magnitude. It is for learning, not for wallet recovery.

Some scripts here generate real mnemonics and some can sign and broadcast real
Bitcoin transactions. Review a script before running it, test with `--dry-run`
where supported, and never commit generated seed phrases (the root `.gitignore`
ignores `seeds.txt`, `test-seeds.txt`, `addresses.txt`, reports, and other local
output files under `cli/lab/`).

A quick mnemonic note: a 12-word BIP39 mnemonic carries 128 bits of entropy,
which matches the practical security level of secp256k1 private keys; 24 words
add entropy margin but do not increase the effective security of the derived
Bitcoin keys beyond roughly 128 bits.

## Experiments

| Directory | Description |
|---|---|
| [`brain-derive-scanner/`](brain-derive-scanner/README.md) | Tests passphrases from a quote list against early Bitcoin addresses. |
| [`gen-derive-balance/`](gen-derive-balance/README.md) | Generates wallets, derives addresses, and checks their balances in a loop. |
| [`gen-derive-sweep/`](gen-derive-sweep/README.md) | Checks seed phrases for funds and can sweep them to a destination address. |
| [`sweeper-rust/`](sweeper-rust/README.md) | Rust ZMQ-based sweeper experiment with RBF fee bumping. |

Each directory has its own README with usage and warnings. The shell scripts
expect the btcx binaries from `cli/dist/`; check the `CLI_DIR`/`BIN_DIR`
setting at the top of each script and adjust it if your binaries live elsewhere.
See the main [CLI documentation](../README.md) for building the tools.

## Donations

If you find this project useful, you can support its development with Bitcoin.

```
bc1q6jskxdgjevhs407gw0th2k3tkzg092hsymu72d
```

Scan or tap:

![Bitcoin donation QR code](bc1q6jskxdgjevhs407gw0th2k3tkzg092hsymu72d.png)

## Disclaimer

Educational software, provided as-is with no warranties. Use at your own risk.