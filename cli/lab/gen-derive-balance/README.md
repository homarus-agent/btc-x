# gen-derive-balance

Simple scripts that **generate a wallet → derive addresses → check balances**.

## How it works

1. Generate a BIP39 mnemonic (12 words).
2. Derive 3 Bitcoin addresses from it (`m/44'/0'/0'/0/i`).
3. Check the balances of those addresses.
4. Wait, then repeat (depending on the script).

The scripts call the btcx binaries from `CLI_DIR` (set at the top of each
script; see the note below if your binaries are elsewhere).

## Scripts

| Script | What it does |
|---|---|
| `run01.sh` | Runs **once**. Saves the mnemonic to `seeds.txt` and addresses to `addresses.txt`. |
| `run02.sh` | Runs **forever** until it finds a non-zero balance. Overwrites `seeds.txt` and `addresses.txt` on each try. |
| `run03.sh` | Runs up to `COUNT` times, stopping early if it finds a non-zero balance. |

## Settings

Edit these at the top of the scripts:

- `CLI_DIR` — where the CLI tools live (the scripts currently use `../../cli/dist`, relative to the working directory; adjust if your binaries are elsewhere)
- `DELAY` — seconds to wait between tries
- `COUNT` — how many tries (`run03.sh` only)
- `MNEMONIC_FILE`, `ADDRESSES_FILE` — output files (`run02.sh` and `run03.sh`)

Generated `seeds.txt`, `addresses.txt`, `funded.txt`, and `stop.txt` are local
output and should not be committed (covered by the root `.gitignore`).

## Usage

Run from this directory:

```bash
./run01.sh
```

Stop a loop with `Ctrl+C`.

## Donations

If you find this project useful, you can support its development with Bitcoin.

```
bc1q6jskxdgjevhs407gw0th2k3tkzg092hsymu72d
```

Scan or tap:

![Bitcoin donation QR code](bc1q6jskxdgjevhs407gw0th2k3tkzg092hsymu72d.png)

## Disclaimer

Educational software, provided as-is with no warranties. Use at your own risk.