# blockstream-balance-loop

Reads Bitcoin addresses one per line, queries the Blockstream Esplora API for
their balances, and stops at the first address with a non-zero balance.

## Synopsis

```bash
./dist/blockstream-balance-loop [-h] [-V] [--] [FILE]
```

## Arguments

- `FILE` — optional input file containing one address per line. Omit it or use
  `-` to read from stdin.
- `--` — end of options.

## Output

Writes one plain-text line per checked address to stdout:

```text
Address: 12cbQLTFMXRnSzktFkuoG3eHoMeFtpTu3S, Balance: 12345 satoshis
```

Errors and diagnostics go to stderr.

## Exit codes

- `0` success (input processed, including when a funded address was found)
- `1` runtime failure (lookup or input read failed)
- `2` usage error (bad arguments or unreadable input file)

## Examples

```bash
./dist/blockstream-balance-loop addresses.txt
echo 12cbQLTFMXRnSzktFkuoG3eHoMeFtpTu3S | ./dist/blockstream-balance-loop
./dist/blockstream-balance-loop - <<< 12cbQLTFMXRnSzktFkuoG3eHoMeFtpTu3S
```
