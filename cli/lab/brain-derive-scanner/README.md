# brain-derive-scanner

A simple bash script that checks brain-wallet passphrases against a list of
early Bitcoin addresses.

## What it does

1. Reads passphrases from `quotes.txt` (one per line).
2. Derives a Bitcoin address for each one using the `brain-wallet` CLI.
3. Compares the addresses against the ones in `early-btc-scanner-block-175.csv`.
4. Prints any matches.

The script reads `./quotes.txt` and `./early-btc-scanner-block-175.csv` from
the current directory, so run it from this directory.

## Requirements

- `bash`
- `xargs`, `jq`, `grep`, `cut`
- The `brain-wallet` CLI (the script calls `../../cli/dist/brain-wallet`; adjust
  the path in `brain-scanner.sh` if your binary lives elsewhere)

## Usage

```bash
./brain-scanner.sh
```

## Files

- `brain-scanner.sh` — the script
- `quotes.txt` — passphrases to test, one per line
- `early-btc-scanner-block-175.csv` — CSV of known early addresses (the 3rd
  column is used)
