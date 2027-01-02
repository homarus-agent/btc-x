#!/usr/bin/env bash
#
# audit-wallet.sh - read-only balance audit for a single BIP39 mnemonic.
#
# Derives the first N addresses for every derivation template shipped with
# all-address-types, asks an Esplora-compatible API for their balances, and
# prints a report.
#
# What this script deliberately does NOT do:
#   - sign or build transactions
#   - broadcast anything
#   - write the mnemonic, seed, private keys, or WIFs anywhere
#
# The derivation JSON is piped through jq in memory and reduced to public
# fields (template, path, scheme, address) before it is stored in the temp
# directory. Only public data ever reaches disk.
#
# Use --network to select mainnet (default), testnet, signet or regtest.
#
# The BIP39 passphrase is not supported: all-address-types uses an empty
# passphrase. Wallets created with a passphrase will show the wrong addresses.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(cd "$SCRIPT_DIR/../../.." && pwd)"

# ---------------------------------------------------------------------------
# Defaults
# ---------------------------------------------------------------------------

COUNT=5
NETWORK="mainnet"
API="https://blockstream.info/api"
API_EXPLICIT=false
TIMEOUT=15
DELAY_MS=100
FUNDED_ONLY=false
OUTPUT_JSON=false
FAIL_IF_FUNDED=false
MNEMONIC_FILE=""
BIN=""

# ---------------------------------------------------------------------------
# Helpers
# ---------------------------------------------------------------------------

usage() {
    cat <<'EOF'
Usage: audit-wallet.sh [OPTIONS]

Read-only balance audit for one BIP39 mnemonic. Derives the first N addresses
for every derivation template in the toolkit, queries an Esplora-compatible
API, and prints the balances. No signing, no broadcasting.

The mnemonic is read from stdin. When stdin is a terminal it is prompted for
with echo disabled. It is never printed and never written to disk.

Options:
  -n, --count N        addresses per derivation template (default: 5)
      --network NET    mainnet, testnet, signet or regtest (default: mainnet)
      --api URL        Esplora API root (default: the selected network's API;
                       regtest defaults to http://127.0.0.1:3000). Use your own
                       instance to avoid leaking your address set to a third
                       party.
      --timeout SECS   per-request timeout (default: 15)
      --delay MS       pause between API requests (default: 100)
      --mnemonic-file F
                       read the mnemonic from F instead of stdin. A single
                       mnemonic per file; the file should be mode 600.
      --funded-only    only print addresses with a non-zero balance
      --json           emit the report as JSON instead of a table
      --fail-if-funded exit 3 when any audited address holds funds
  -h, --help           show this help
      --version        show the script version

Exit codes:
  0  audit completed (regardless of balances)
  2  usage or runtime error
  3  audit completed and --fail-if-funded was set while funds were found
  4  audit completed but at least one address could not be queried

Examples:
  printf '%s\n' "$MNEMONIC" | ./audit-wallet.sh -n 5
  ./audit-wallet.sh --mnemonic-file ~/.wallet.seed --json > audit.json
  ./audit-wallet.sh --api http://127.0.0.1:3000 --funded-only
EOF
}

die() {
    printf 'error: %s\n' "$*" >&2
    exit 2
}

warn() {
    printf 'warning: %s\n' "$*" >&2
}

version() {
    printf 'audit-wallet.sh 1.0.0\n'
}

require_tool() {
    command -v "$1" >/dev/null 2>&1 || die "required tool not found: $1"
}

# Locates the all-address-types binary.
find_binary() {
    local candidate

    if [[ -n "${BTCX_ALL_ADDRESS_TYPES:-}" ]]; then
        [[ -x "$BTCX_ALL_ADDRESS_TYPES" ]] ||
            die "BTCX_ALL_ADDRESS_TYPES is not executable: $BTCX_ALL_ADDRESS_TYPES"
        BIN="$BTCX_ALL_ADDRESS_TYPES"
        return
    fi

    for candidate in \
        "$PROJECT_ROOT/cli/dist/all-address-types" \
        "$PROJECT_ROOT/cli/target/release/all-address-types" \
        "$PROJECT_ROOT/cli/target/debug/all-address-types"; do
        if [[ -x "$candidate" ]]; then
            BIN="$candidate"
            return
        fi
    done

    candidate="$(command -v all-address-types || true)"
    if [[ -n "$candidate" ]]; then
        BIN="$candidate"
        return
    fi

    die "all-address-types not found; run cli/scripts/build/build.sh --release or set BTCX_ALL_ADDRESS_TYPES"
}

# Prints the octal permission bits of a file, or nothing when stat fails.
file_mode() {
    stat -c '%a' "$1" 2>/dev/null || stat -f '%Lp' "$1" 2>/dev/null || true
}

# Normalises a mnemonic: strip CRs, collapse runs of whitespace, trim ends.
normalize_mnemonic() {
    printf '%s' "$1" | tr -d '\r' | tr -s '[:space:]' ' ' | sed -e 's/^ //' -e 's/ $//'
}

# Reads the mnemonic from --mnemonic-file, or stdin (hidden input on a TTY).
read_mnemonic() {
    local mnemonic mode

    if [[ -n "$MNEMONIC_FILE" ]]; then
        [[ -r "$MNEMONIC_FILE" ]] || die "cannot read mnemonic file: $MNEMONIC_FILE"
        mode="$(file_mode "$MNEMONIC_FILE")"
        if [[ -n "$mode" && "$mode" != "600" && "$mode" != "400" ]]; then
            warn "mnemonic file is mode $mode; consider: chmod 600 $MNEMONIC_FILE"
        fi
        mnemonic="$(<"$MNEMONIC_FILE")"
    elif [[ -t 0 ]]; then
        printf 'BIP39 mnemonic (input hidden): ' >&2
        IFS= read -rs mnemonic || die "failed to read mnemonic"
        printf '\n' >&2
    else
        IFS= read -r mnemonic || true
    fi

    mnemonic="$(normalize_mnemonic "$mnemonic")"
    [[ -n "$mnemonic" ]] || die "no mnemonic supplied (use --mnemonic-file or pipe one in)"

    printf '%s' "$mnemonic"
}

# Derives the address set and reduces it to public fields only.
#
# The full JSON contains private keys and WIFs, so it stays in a shell variable
# and is immediately reduced to a TSV of public values.
derive_addresses() {
    local mnemonic="$1" output="$2" derivation_json

    if ! derivation_json="$("$BIN" --network "$NETWORK" --count "$COUNT" --mnemonic "$mnemonic" 2>"$output.derive.err")"; then
        printf 'error: address derivation failed\n' >&2
        sed 's/^/  /' "$output.derive.err" >&2 || true
        exit 2
    fi

    jq -r '
        .[] as $group
        | $group.addresses[]
        | [
            $group.template,
            $group.script_type,
            (.index // ""),
            .derivation,
            .address
          ]
        | join("\u001f")
    ' <<<"$derivation_json" >"$output" || die "failed to parse derivation output"
}

# Fetches one address from the API and prints "balance utxos pending txs".
# Returns non-zero when every attempt failed.
fetch_address() {
    local address="$1" attempt body code parsed

    for attempt in 1 2 3; do
        body="$(curl --silent --show-error --max-time "$TIMEOUT" \
            --write-out $'\n%{http_code}' "$API/address/$address")" || body=$'\n000'
        code="${body##*$'\n'}"
        body="${body%$'\n'*}"

        case "$code" in
            200)
                if parsed="$(jq -r '
                    def n: (. // 0);
                    [
                        ((.chain_stats.funded_txo_sum | n) - (.chain_stats.spent_txo_sum | n)),
                        ((.chain_stats.funded_txo_count | n) - (.chain_stats.spent_txo_count | n)),
                        ((.mempool_stats.funded_txo_sum | n) - (.mempool_stats.spent_txo_sum | n)),
                        ((.chain_stats.tx_count | n) + (.mempool_stats.tx_count | n))
                    ]
                    | @tsv
                ' <<<"$body")"; then
                    printf '%s\n' "$parsed"
                    return 0
                fi
                code="invalid-json"
                ;;
            429)
                # Rate limited: back off before retrying.
                ((attempt < 3)) || break
                sleep "$((attempt * 2))"
                ;;
            5*)
                # Transient server error: short backoff.
                ((attempt < 3)) || break
                sleep "$attempt"
                ;;
            *)
                # 4xx or no response: retrying will not help.
                break
                ;;
        esac
    done

    if [[ "$code" == "invalid-json" ]]; then
        printf 'response was not valid JSON\n' >&2
    else
        printf 'HTTP status %s\n' "$code" >&2
    fi
    return 1
}

# Pauses between requests when configured.
maybe_delay() {
    local seconds
    if ((DELAY_MS > 0)); then
        printf -v seconds '%d.%03d' $((DELAY_MS / 1000)) $((DELAY_MS % 1000))
        sleep "$seconds"
    fi
}

# ---------------------------------------------------------------------------
# Argument parsing
# ---------------------------------------------------------------------------

while (($# > 0)); do
    case "$1" in
        -n | --count)
            (($# >= 2)) || die "$1 requires a value"
            COUNT="$2"
            shift 2
            ;;
        --network)
            (($# >= 2)) || die "$1 requires a value"
            NETWORK="${2,,}"
            shift 2
            ;;
        --network=*)
            NETWORK="${1#*=}"
            NETWORK="${NETWORK,,}"
            shift
            ;;
        --api)
            (($# >= 2)) || die "$1 requires a value"
            API="${2%/}"
            API_EXPLICIT=true
            shift 2
            ;;
        --timeout)
            (($# >= 2)) || die "$1 requires a value"
            TIMEOUT="$2"
            shift 2
            ;;
        --delay)
            (($# >= 2)) || die "$1 requires a value"
            DELAY_MS="$2"
            shift 2
            ;;
        --mnemonic-file)
            (($# >= 2)) || die "$1 requires a value"
            MNEMONIC_FILE="$2"
            shift 2
            ;;
        --funded-only)
            FUNDED_ONLY=true
            shift
            ;;
        --json)
            OUTPUT_JSON=true
            shift
            ;;
        --fail-if-funded)
            FAIL_IF_FUNDED=true
            shift
            ;;
        -h | --help)
            usage
            exit 0
            ;;
        --version)
            version
            exit 0
            ;;
        --)
            shift
            (($# == 0)) || die "unexpected argument: $1"
            ;;
        *)
            die "unknown argument: $1 (try --help; mnemonics are never accepted as arguments)"
            ;;
    esac
done

[[ "$COUNT" =~ ^[0-9]+$ ]] || die "--count must be a positive integer"
((COUNT > 0)) || die "--count must be greater than zero"
((COUNT <= 500)) || die "--count is capped at 500 to stay polite to public APIs"
[[ "$TIMEOUT" =~ ^[0-9]+$ ]] || die "--timeout must be an integer number of seconds"
[[ "$DELAY_MS" =~ ^[0-9]+$ ]] || die "--delay must be an integer number of milliseconds"
case "$NETWORK" in
    mainnet | bitcoin | btc)
        NETWORK="mainnet"
        DEFAULT_API="https://blockstream.info/api"
        ;;
    testnet | testnet3)
        NETWORK="testnet"
        DEFAULT_API="https://blockstream.info/testnet/api"
        ;;
    signet)
        DEFAULT_API="https://blockstream.info/signet/api"
        ;;
    regtest)
        DEFAULT_API="http://127.0.0.1:3000"
        ;;
    *)
        die "--network must be one of mainnet, testnet, signet, regtest"
        ;;
esac
if [[ "$API_EXPLICIT" == false ]]; then
    API="$DEFAULT_API"
fi
[[ "$API" =~ ^https?:// ]] || die "--api must be an http(s) URL"

require_tool jq
require_tool curl
require_tool tr
require_tool sed

# ---------------------------------------------------------------------------
# Run
# ---------------------------------------------------------------------------

find_binary

WORK_DIR="$(mktemp -d "${TMPDIR:-/tmp}/btcx-audit.XXXXXX")"
chmod 700 "$WORK_DIR"
cleanup() {
    rm -rf "$WORK_DIR"
}
trap cleanup EXIT INT TERM

MNEMONIC="$(read_mnemonic)"

API_HOST="${API#*://}"
API_HOST="${API_HOST%%/*}"
API_NAME="${API_HOST%%:*}"
if [[ "$API_NAME" != "127.0.0.1" && "$API_NAME" != "localhost" && "$API_NAME" != "[::1]" ]]; then
    warn "querying $API_HOST reveals this address set to that provider; use --api with your own Esplora instance for privacy"
fi

if [[ "$OUTPUT_JSON" == false ]]; then
    printf 'Deriving %d addresses per template...\n' "$COUNT" >&2
fi

derive_addresses "$MNEMONIC" "$WORK_DIR/addresses.tsv"
unset MNEMONIC

TOTAL_ROWS="$(wc -l <"$WORK_DIR/addresses.tsv" | tr -d ' ')"
((TOTAL_ROWS > 0)) || die "derivation produced no addresses"

# Public report rows: template, scheme, path, index, address, utxos, sats,
# pending, txs. Plus separate error rows.
: >"$WORK_DIR/report.tsv"
: >"$WORK_DIR/errors.tsv"

declare -A SEEN=()
declare -A BALANCE=() UTXOS=() PENDING=() TXS=()
declare -A FAILED=()

UNIQUE_TOTAL=0
CHECKED=0
FUNDED_COUNT=0
TOTAL_SATS=0
TOTAL_PENDING=0
ERROR_COUNT=0

if [[ "$OUTPUT_JSON" == false ]]; then
    printf '\n%-12s %-24s %-64s %5s %15s %12s %4s\n' \
        SCHEME PATH ADDRESS UTXO SATS PENDING TXS
    printf '%s\n' "---------------------------------------------------------------------------------------------------------------------------------------------------------------"
fi

# Fields are separated by 0x1f rather than a tab: bash treats tab as IFS
# whitespace, which collapses the empty index field of the root template.
while IFS=$'\x1f' read -r template scheme index path address; do
    [[ -n "$address" ]] || continue

    if [[ -z "${SEEN[$address]+set}" ]]; then
        SEEN[$address]=1
        UNIQUE_TOTAL=$((UNIQUE_TOTAL + 1))

        if query="$(fetch_address "$address" 2>"$WORK_DIR/curl.err")"; then
            read -r balance utxos pending txs <<<"$query"
            BALANCE[$address]="$balance"
            UTXOS[$address]="$utxos"
            PENDING[$address]="$pending"
            TXS[$address]="$txs"
            CHECKED=$((CHECKED + 1))
        else
            FAILED[$address]=1
            reason="$(tr '\n\t' '  ' <"$WORK_DIR/curl.err" | sed -e 's/  */ /g' -e 's/ $//')"
            printf '%s\t%s\t%s\n' "$address" "$path" "${reason:-request failed}" >>"$WORK_DIR/errors.tsv"
        fi

        if ((UNIQUE_TOTAL % 10 == 0)) && [[ -t 2 && "$OUTPUT_JSON" == false ]]; then
            printf '\rQueried %d/%d addresses...' "$UNIQUE_TOTAL" "$TOTAL_ROWS" >&2
        fi

        maybe_delay
    fi

    if [[ -n "${FAILED[$address]+set}" ]]; then
        if [[ "$OUTPUT_JSON" == false ]]; then
            printf '%-12s %-24s %-64s %5s %15s %12s %4s\n' \
                "$scheme" "$path" "$address" "err" "-" "-" "-"
        fi
        continue
    fi

    balance="${BALANCE[$address]}"
    utxos="${UTXOS[$address]}"
    pending="${PENDING[$address]}"
    txs="${TXS[$address]}"

    if [[ "$FUNDED_ONLY" == true ]] && ((balance == 0 && pending == 0)); then
        continue
    fi

    printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
        "$template" "$scheme" "$path" "$index" "$address" \
        "$utxos" "$balance" "$pending" "$txs" >>"$WORK_DIR/report.tsv"

    if [[ "$OUTPUT_JSON" == false ]]; then
        printf '%-12s %-24s %-64s %5s %15s %12s %4s\n' \
            "$scheme" "$path" "$address" "$utxos" "$balance" "$pending" "$txs"
    fi
done <"$WORK_DIR/addresses.tsv"

if [[ -t 2 && "$OUTPUT_JSON" == false ]]; then
    printf '\r\033[K' >&2
fi

# Totals are computed from the unique address set: some templates derive the
# same address, and summing per row would double count those funds.
for audited_address in "${!BALANCE[@]}"; do
    TOTAL_SATS=$((TOTAL_SATS + BALANCE[$audited_address]))
    TOTAL_PENDING=$((TOTAL_PENDING + PENDING[$audited_address]))
    if ((BALANCE[$audited_address] > 0 || PENDING[$audited_address] > 0)); then
        FUNDED_COUNT=$((FUNDED_COUNT + 1))
    fi
done

ERROR_COUNT="$(wc -l <"$WORK_DIR/errors.tsv" | tr -d ' ')"
ERROR_COUNT="${ERROR_COUNT:-0}"

# ---------------------------------------------------------------------------
# Output
# ---------------------------------------------------------------------------

if [[ "$OUTPUT_JSON" == true ]]; then
    jq --indent 4 -n \
        --arg network "$NETWORK" \
        --argjson count "$COUNT" \
        --argjson total_sats "$TOTAL_SATS" \
        --argjson total_pending "$TOTAL_PENDING" \
        --argjson funded_addresses "$FUNDED_COUNT" \
        --argjson addresses_queried "$CHECKED" \
        --argjson addresses_unique "$UNIQUE_TOTAL" \
        --rawfile report "$WORK_DIR/report.tsv" \
        --rawfile errors "$WORK_DIR/errors.tsv" '
        def columns: split("\n") | map(select(length > 0) | split("\t"));
        def rows:
            columns
            | map({
                template: .[0],
                script_type: .[1],
                derivation: .[2],
                index: (.[3] | if . == "" then null else tonumber end),
                address: .[4],
                utxo_count: (.[5] | tonumber),
                balance_satoshis: (.[6] | tonumber),
                pending_satoshis: (.[7] | tonumber),
                transaction_count: (.[8] | tonumber)
              });
        def error_rows:
            columns
            | map({address: .[0], derivation: .[1], message: .[2]});
        {
            network: $network,
            read_only: true,
            count_per_template: $count,
            addresses_queried: $addresses_queried,
            addresses_unique: $addresses_unique,
            funded_addresses: $funded_addresses,
            total_balance_satoshis: $total_sats,
            total_pending_satoshis: $total_pending,
            addresses: ($report | rows),
            errors: ($errors | error_rows)
        }
    '
else
    printf '%s\n' "---------------------------------------------------------------------------------------------------------------------------------------------------------------"
    printf 'TOTAL: %d sats confirmed, %d sats pending (%d of %d unique addresses funded, %d queried)\n' \
        "$TOTAL_SATS" "$TOTAL_PENDING" "$FUNDED_COUNT" "$UNIQUE_TOTAL" "$CHECKED"
    if ((ERROR_COUNT > 0)); then
        printf 'ERRORS: %d address(es) could not be queried:\n' "$ERROR_COUNT"
        while IFS=$'\t' read -r address path reason; do
            [[ -n "$address" ]] || continue
            printf '  %s (%s): %s\n' "$address" "$path" "$reason"
        done <"$WORK_DIR/errors.tsv"
    fi
    printf '\nread-only audit: nothing was signed or broadcast.\n'
fi

if ((ERROR_COUNT > 0)); then
    exit 4
fi
if [[ "$FAIL_IF_FUNDED" == true ]] && ((FUNDED_COUNT > 0)); then
    exit 3
fi

exit 0
