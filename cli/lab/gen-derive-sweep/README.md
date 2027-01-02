# gen-derive-sweep

Bash scripts that check Bitcoin seed phrases for money and, if the sweep is not
dry-run, move it to a destination address you choose.

**Warning:** `seed-sweep.sh` sends real Bitcoin. There is no "are you sure?"
prompt. Always test with `--dry-run` first.

Mainnet only. Empty BIP39 passphrase only (the derivation tools hardcode it).

## How it works

1. Take a seed phrase (12 or 24 words).
2. Create the first few addresses from it (all common address types, or a
   selected subset).
3. Ask Esplora-compatible APIs (default: `blockstream.info` and
   `mempool.emzy.de`) whether each address has funds.
4. Stop at the first funded address.
5. Build, sign, and broadcast a transaction sending all of it to your
   destination address.

## Files

| File | What it does |
|---|---|
| `seed-sweep.sh` | The main script. One seed phrase in, sweep out. |
| `run01.sh` | Runs forever: makes a new random seed, writes it to `seeds.txt`, and runs the sweeper for 3 addresses per template. |
| `run02.sh` | Same idea as `run01.sh`, but only checks native segwit (`bc1q...`) addresses, uses a delay, and rotates between two APIs. |
| `test-seeds.sh` | Runs the sweeper on every seed in `test-seeds.txt`, forever (with a pause between passes), and writes a JSON report per seed. |
| `seeds.txt` | Generated/local seeds saved by the run scripts (one per line). Ignored by git. |
| `test-seeds.txt` | Local test seed list. Currently placeholders — fill it with public test vectors for testing only. Ignored by git. |

Both `run01.sh` and `run02.sh` overwrite `seeds.txt` on each iteration, and
none of them contain a real destination address — replace
`bc1qYOURADDRESSHERE` before using them with something other than `--dry-run`.
The scripts look for the btcx binaries in the `CLI_DIR`/`BIN_DIR` path set in
each script; adjust it if your binaries live elsewhere.

## Usage

Check one seed phrase:

```bash
./seed-sweep.sh --mnemonic-file seed.txt --destination bc1qYOURADDRESSHERE
```

Safe test (signs but does NOT send anything):

```bash
./seed-sweep.sh --mnemonic-file seed.txt --dry-run --destination bc1qYOURADDRESSHERE
```

Run from this directory. `./seed-sweep.sh --help` prints the full usage.

## Useful options

- `-n`, `--count N` — how many addresses to check per template (default 10).
- `--address-type T` — only check one type (repeatable or comma-separated):
  `p2pkh`, `p2sh-p2wpkh`, `p2wpkh`, `p2tr` (aliases such as `legacy`,
  `nested-segwit`, `native-segwit`, `taproot` are also accepted).
- `--api URLS` — comma-separated Esplora API roots to rotate between.
- `--timeout SECS` — per-request timeout (default 30).
- `--delay MS` — base delay between balance requests (default 250, with up to
  50% random jitter added).
- `--fee-rate N` — fee rate in sat/vB (otherwise from the fee estimate, else 2).
- `--fee-target N` — confirmation target for fee estimation (default 2).
- `--max-fee-percent N` — refuse to broadcast if the fee exceeds N percent of
  the swept amount (default 10).
- `--mnemonic M` — the seed phrase, or `-` to read it from stdin.
- `--destination ADDRESS` — destination address for the sweep.
- `--mnemonic-file FILE` — read the seed from a file instead of `--mnemonic`.
- `--bin-dir DIR` — directory holding the btcx binaries.
- `--report FILE` — save a public JSON summary (no keys).
- `--dry-run` — build, sign, and verify, but don't broadcast. Use this first.
- `-h`, `--help` / `--version` — usage and version information.

## Exit codes

- `0` — finished (nothing found, or sweep broadcast)
- `2` — usage, validation, or runtime error
- `3` — money found but not broadcast (dry-run, dust, or fee too high)
- `4` — scan incomplete (some websites didn't answer)

## Stop a loop script

`run01.sh`, `run02.sh`, and `test-seeds.sh` run forever. Press `Ctrl+C` to
stop them. Reports written by `test-seeds.sh` (`report-pass*.json`) are ignored
by git.

## Donations

If you find this project useful, you can support its development with Bitcoin.

```
bc1q6jskxdgjevhs407gw0th2k3tkzg092hsymu72d
```

Scan or tap:

![Bitcoin donation QR code](bc1q6jskxdgjevhs407gw0th2k3tkzg092hsymu72d.png)

## Disclaimer

Educational software, provided as-is with no warranties. Use at your own risk.