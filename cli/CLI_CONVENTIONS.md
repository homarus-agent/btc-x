# CLI Conventions

When writing or reviewing command-line programs, follow these conventions.  
They are the **default**. If a request conflicts with them, flag the conflict and confirm before proceeding.  
When reviewing existing CLI code, check against this list and report violations.

## Command Structure

```
program [global options] <subcommand> [subcommand options] [parameters]
```

- Global options go **before** the subcommand.
- Subcommand options come after the subcommand.
- Pass every input as a named parameter (`--name VALUE` or `--name=VALUE`);
  do not rely on positional arguments.
- Boolean parameters use explicit flag pairs (`--flag` / `--no-flag`).

## Options

- **Short flags**: single dash + one letter (`-v`, `-h`).  
  Prefer them only when they are genuinely useful and widely expected.  
  Do not invent short flags just for completeness.
- **Long options**: double dash + word (`--verbose`, `--help`).
- Options with values: support both `--output FILE` and `--output=FILE`.
- Boolean flags take no value. Prefer explicit pairs `--flag` / `--no-flag` for toggles.
- Use `=` syntax for values that contain spaces or start with a dash.
- Treat `-` and `--` specially:
  - `-` usually means stdin/stdout
  - `--` ends option parsing; anything following it is rejected because inputs use named parameters

### Standard Option Meanings (do not redefine)

| Flag              | Meaning                     |
|-------------------|-----------------------------|
| `-h`, `--help`    | Show help                   |
| `-V`, `--version` | Show version                |
| `-v`, `--verbose` | Increase verbosity          |
| `-q`, `--quiet`   | Decrease verbosity          |
| `-o`, `--output`  | Output file / destination   |
| `-f`, `--force`   | Force / overwrite           |
| `-n`, `--dry-run` | Show what would happen      |
| `-c`, `--config`  | Config file                 |

## Exit Codes

| Code     | Meaning                                      |
|----------|----------------------------------------------|
| `0`      | Success                                      |
| `1`      | Generic failure                              |
| `2`      | Usage error (bad arguments / invalid options)|
| `3–125`  | Other specific error classes (document them) |

## Streams

- **Results and data** → `stdout`  
  (must be pipe-friendly: stdout contains *only* the intended output)
- **Diagnostics, progress, warnings, logs** → `stderr`
- Never print progress bars or status lines to stdout.

## JSON Output

- Pretty-print with **four spaces** of indentation and a trailing newline on stdout.
- Use `snake_case` keys and full descriptive names rather than ad-hoc
  abbreviations: `script_type` (not `address_type`), `description` (not
  `style`), `private_key_wif` (not `wif`), `transaction_id` (not `txid`),
  `virtual_size` (not `vsize`), and `value_satoshis` (not `sats`). Use a
  `_hex` suffix only when the encoding is part of the field's meaning.
- Keep the same vocabulary across tools: `derivation`, `derivation_pattern`,
  `bip39_mnemonic`, `bip39_passphrase`, `bip39_seed`, `xpub`, `xprv`,
  `script_type`, `address`.
- Match the layout and naming of the JSON files written by `gen-electrum-wallets`
  (`Electrum` wallet files and `btcpay-import.json`); do not drop fields when
  renaming them. In particular, use Electrum's `xpub`, `xprv` and `derivation`
  names for extended keys and derivation paths.

## Arguments & Parameters

- Pass every input as a named parameter (`--name VALUE` or `--name=VALUE`) so callers can skip optionals cleanly and never depend on argument order.
- Accept JSON strings for complex or nested values (single-quoted on the shell is fine).
- Prefer a dedicated subcommand that reads from a file or stdin when the data is large or deeply nested.
- Booleans use flag pairs (`--flag` / `--no-flag`). Use `null` or `""` to mean “skip this parameter”.
- Validate types and ranges; fail fast with a clear message and exit code `2`.

## Behavior

- Every command and subcommand supports `--help` with:
  - Usage line
  - Per-parameter documentation (name, type, required/optional)
  - Exit codes
- If stdin is not a TTY, do **not** prompt. Read piped input or fail cleanly.
- Respect conventional environment variables (`NO_COLOR`, `XDG_CONFIG_HOME`, `FORCE_COLOR`, etc.) where relevant.
- Version output: `name version` on a single line (machine-parseable).
- Be silent on success unless `--verbose` is set (“no news is good news”).

## Design Notes

- Prefer long options as the primary interface; short options are optional sugar.
- Keep the distinction between flags and value-taking named parameters sharp.
- When a tool is primarily meant for scripts, optimize for predictability and piping over interactive convenience.
- Document every non-zero exit code.

---

These rules produce CLIs that are pleasant for humans, reliable for scripts, and consistent with the best modern tools (Git, Docker, cargo, kubectl, gh, ripgrep, etc.).
```