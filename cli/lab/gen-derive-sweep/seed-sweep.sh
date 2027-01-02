#!/usr/bin/env bash
#
# seed-sweep.sh - derive addresses from one BIP39 mnemonic, find the first
# funded address, and sweep it to a destination address you control.
#
# WARNING: this signs and broadcasts transactions that move real bitcoin.
# Test with --dry-run first.
#
# Mainnet only. Empty BIP39 passphrase only (the derivation tools hardcode it).
#
# Reading order:
#   main()                 top-level flow
#   parse_args()           command line
#   derive_addresses()     mnemonic -> candidate addresses
#   scan_for_funds()       stop at the first funded address
#   sign_sweep_tx()        create and sign until the fee is stable
#   verify_signed_tx()     safety checks before broadcast
#   broadcast_sweep()      send the signed transaction

set -euo pipefail

# ---------------------------------------------------------------------------
# Defaults
# ---------------------------------------------------------------------------
COUNT=10
API_POOL="https://blockstream.info/api,https://mempool.emzy.de/api"
TIMEOUT=30
DELAY_MS=250
FEE_TARGET=2
FEE_RATE=""
MAX_FEE_PERCENT=10
DRY_RUN=false
REPORT_FILE=""
BIN_DIR="../../cli/dist"

# One binary per derivation path template under $BIN_DIR. Each is called with
# "--count $COUNT --mnemonic $mnemonic" and returns JSON with an "addresses" array.
DERIVATION_TOOLS=(
    m-0-i
    m-44h-0h-0h-0-i
    m-84h-0h-0h-0-i
    m-49h-0h-0h-0-i
    m-0h-0-i
    m-44h-0h-0h-0
    m-86h-0h-0h-i
)

MNEMONIC=""
MNEMONIC_ARG=""
MNEMONIC_FILE=""
DESTINATION=""
ADDRESS_TYPES=""
REQUESTED_TYPES=()

# ---------------------------------------------------------------------------
# Small helpers
# ---------------------------------------------------------------------------
die() { printf 'error: %s\n' "$*" >&2; exit 2; }
warn() { printf 'warning: %s\n' "$*" >&2; }
info() { printf '%s\n' "$*" >&2; }
version() { printf 'seed-sweep.sh 1.0.0\n'; }

require_tool() {
    command -v "$1" >/dev/null 2>&1 || die "required tool not found: $1"
}

need_value() {
    (($# >= 2)) || die "$1 requires a value"
}

is_uint() {
    [[ "$1" =~ ^[0-9]+$ ]]
}

# Describe the top-level shape of a JSON document, for error messages.
json_shape() {
    if [[ -z "$1" ]]; then
        printf 'no output'
        return
    fi
    jq -r '
        if type == "array" then
            if length == 0 then "an empty array"
            elif (.[0] | type) == "object" then
                "an array of objects (keys: " + ((.[0] | keys_unsorted) | join(", ")) + ")"
            else "an array of " + (.[0] | type) + "s"
            end
        elif type == "object" then
            "an object (keys: " + (keys_unsorted | join(", ")) + ")"
        else type end
    ' 2>/dev/null <<<"$1" || printf 'unparseable JSON'
}

# Different builds of fetch-utxos describe their output differently: a bare
# array of UTXOs, a single UTXO object, or an object that wraps the array with
# metadata such as the address. Always return a plain array of UTXO objects.
normalize_utxos() {
    jq '
        def normalize_row:
            if has("transaction_id") or has("value_satoshis") or has("output_index") then
                . + {
                    txid: (.transaction_id // .txid),
                    vout: (.output_index // .vout),
                    value: (.value_satoshis // .value)
                }
                | del(.transaction_id, .output_index, .value_satoshis)
            else . end;
        def utxo_rows:
            if type == "array" then
                if length > 0 and all(.[]; type == "object" and (has("value") or has("value_satoshis"))) then map(normalize_row)
                else ([ .[] | utxo_rows ] | add // [])
                end
            elif type == "object" then
                if (has("value") or has("value_satoshis")) and (has("txid") or has("transaction_id") or has("outpoint")) then [ normalize_row ]
                else ([ .[] | utxo_rows ] | add // [])
                end
            else [] end;
        utxo_rows
    ' <<<"$1"
}

usage() {
    cat <<'EOF'
Usage: seed-sweep.sh [OPTIONS] --mnemonic <mnemonic|-> --destination <address>

Derives the first N addresses for every derivation template from one BIP39
mnemonic, checks their balances, stops at the first funded address and sweeps
its spendable outputs to --destination.

WARNING: this signs and broadcasts a transaction that moves real bitcoin,
without a confirmation prompt. Try --dry-run first.

Required options:
      --mnemonic M     BIP39 mnemonic. Pass - to read it from stdin, or use
                       --mnemonic-file to keep it out of argv and shell history.
      --destination ADDRESS
                       Mainnet address that receives the sweep (1..., 3...,
                       bc1q... or bc1p...).

Options:
  -n, --count N        addresses per template (default: 10)
      --address-type T only check addresses of this type; repeat or separate
                       with commas to allow several (default: all)
                       accepted: p2pkh (legacy, 1..., bip44),
                                p2sh-p2wpkh (p2sh, 3..., nested-segwit, bip49),
                                p2wpkh (native-segwit, bc1q..., bip84),
                                p2tr (taproot, bc1p..., bip86)
      --api URLS       Esplora API root, or a comma-separated list of roots.
                       Requests rotate across the list and fall over to the
                       next root when one is rate limited.
                       (default: https://blockstream.info/api)
      --timeout SECS   per-request timeout (default: 30)
      --delay MS       base pause between balance requests (default: 250);
                       a random jitter of up to 50% is added on top
      --fee-rate N     fee rate in sat/vB (default: from /fee-estimates, else 2)
      --fee-target N   confirmation target for the fee estimate (default: 2)
      --max-fee-percent N
                       abort if the fee exceeds N percent of the swept amount
                       (default: 10)
      --mnemonic-file F
                       read the mnemonic from F instead of --mnemonic
      --bin-dir DIR    directory holding the btcx binaries (default: ../../cli/dist)
      --report FILE    write a public JSON report (no keys) to FILE
      --dry-run        build, sign and verify, but do not broadcast
  -h, --help           show this help
      --version        show the script version

Exit codes:
  0  completed: either nothing was funded, or the sweep was broadcast
  2  usage, validation or runtime error
  3  funds were found but the sweep was not broadcast (--dry-run or refusal)
  4  the scan was incomplete because some addresses could not be queried

Examples:
  ./seed-sweep.sh --mnemonic-file ./seed.txt --destination bc1q...
  ./seed-sweep.sh --mnemonic-file ./seed.txt --dry-run --destination bc1q...
  ./seed-sweep.sh --mnemonic-file ./seed.txt --address-type p2wpkh --destination bc1q...
  ./seed-sweep.sh --mnemonic-file ./seed.txt \
      --api https://blockstream.info/api,https://mempool.space/api,https://mempool.emzy.de/api \
      --destination bc1q...
EOF
}

find_binary() {
    local candidate="$BIN_DIR/$1"
    [[ -x "$candidate" ]] || die "not executable: $candidate"
    printf '%s' "$candidate"
}

normalize_mnemonic() {
    printf '%s' "$1" | tr -d '\r' | tr -s '[:space:]' ' ' | sed -e 's/^ //' -e 's/ $//'
}

format_btc() {
    awk -v sats="$1" 'BEGIN { printf "%.8f", sats / 100000000 }'
}

# Round a sat/vB rate times a virtual size up to whole satoshis.
fee_for() {
    awk -v vsize="$1" -v rate="$2" 'BEGIN { printf "%d", int(vsize * rate + 0.999999) }'
}

canonical_address_type() {
    local value="${1,,}"
    value="${value//[[:space:]]/}"

    case "$value" in
        p2pkh | legacy | bip44 | 1 | 1... | 1…) printf 'p2pkh' ;;
        p2sh-p2wpkh | p2sh_p2wpkh | p2sh | nested-segwit | nested_segwit | nestedsegwit | segwit-p2sh | segwit_p2sh | bip49 | 3 | 3... | 3…)
            printf 'p2sh-p2wpkh' ;;
        p2wpkh | native-segwit | native_segwit | nativesegwit | segwit | bech32 | bip84 | witness-v0-keyhash | witness_v0_keyhash | bc1q | bc1q... | bc1q…)
            printf 'p2wpkh' ;;
        p2tr | taproot | bech32m | bip86 | witness-v1-taproot | witness_v1_taproot | bc1p | bc1p... | bc1p…) printf 'p2tr' ;;
        *) return 1 ;;
    esac
}

# ---------------------------------------------------------------------------
# Command line
# ---------------------------------------------------------------------------
parse_args() {
    local arg
    while (($#)); do
        arg="$1"
        case "$arg" in
            --mnemonic=*) MNEMONIC_ARG="${arg#*=}"; shift ;;
            --destination=*) DESTINATION="${arg#*=}"; shift ;;
            --mnemonic) need_value "$@"; MNEMONIC_ARG="$2"; shift 2 ;;
            --destination) need_value "$@"; DESTINATION="$2"; shift 2 ;;
            -n | --count) need_value "$@"; COUNT="$2"; shift 2 ;;
            --address-type | --type) need_value "$@"; REQUESTED_TYPES+=("$2"); shift 2 ;;
            --api) need_value "$@"; API_POOL="${2%/}"; shift 2 ;;
            --timeout) need_value "$@"; TIMEOUT="$2"; shift 2 ;;
            --delay) need_value "$@"; DELAY_MS="$2"; shift 2 ;;
            --fee-rate) need_value "$@"; FEE_RATE="$2"; shift 2 ;;
            --fee-target) need_value "$@"; FEE_TARGET="$2"; shift 2 ;;
            --max-fee-percent) need_value "$@"; MAX_FEE_PERCENT="$2"; shift 2 ;;
            --mnemonic-file) need_value "$@"; MNEMONIC_FILE="$2"; shift 2 ;;
            --bin-dir) need_value "$@"; BIN_DIR="${2%/}"; shift 2 ;;
            --report) need_value "$@"; REPORT_FILE="$2"; shift 2 ;;
            --dry-run) DRY_RUN=true; shift ;;
            -h | --help) usage; exit 0 ;;
            --version) version; exit 0 ;;
            -*) die "unknown argument: $arg (try --help)" ;;
            *) die "unexpected positional argument: $arg (use --mnemonic and --destination)" ;;
        esac
    done

    if [[ -n "$MNEMONIC_FILE" && -n "$MNEMONIC_ARG" ]]; then
        die "use either --mnemonic or --mnemonic-file, not both"
    fi
    if [[ -z "$MNEMONIC_FILE" && -z "$MNEMONIC_ARG" ]]; then
        die "usage: seed-sweep.sh [OPTIONS] --mnemonic <mnemonic|-> --destination <address>"
    fi
    [[ -n "$DESTINATION" ]] ||
        die "--destination is required (usage: seed-sweep.sh [OPTIONS] --mnemonic <mnemonic|-> --destination <address>)"
}

validate_options() {
    is_uint "$COUNT" || die "--count must be a positive integer"
    ((COUNT > 0)) || die "--count must be greater than zero"
    ((COUNT <= 500)) || die "--count is capped at 500"

    is_uint "$TIMEOUT" || die "--timeout must be an integer"
    ((TIMEOUT > 0)) || die "--timeout must be greater than zero"

    is_uint "$DELAY_MS" || die "--delay must be an integer"
    is_uint "$FEE_TARGET" || die "--fee-target must be an integer"
    is_uint "$MAX_FEE_PERCENT" || die "--max-fee-percent must be an integer"

    [[ -z "$FEE_RATE" || "$FEE_RATE" =~ ^[0-9]+([.][0-9]+)?$ ]] ||
        die "--fee-rate must be a non-negative number"
}

parse_api_pool() {
    local endpoint parts
    APIS=()

    IFS=',' read -ra parts <<<"$API_POOL"
    for endpoint in "${parts[@]}"; do
        endpoint="${endpoint//[[:space:]]/}"
        while [[ "$endpoint" == */ ]]; do
            endpoint="${endpoint%/}"
        done
        [[ -n "$endpoint" ]] || continue
        [[ "$endpoint" =~ ^https?:// ]] ||
            die "invalid --api endpoint '$endpoint' (must start with http:// or https://)"
        APIS+=("$endpoint")
    done

    ((${#APIS[@]} > 0)) || die "--api must contain at least one http(s) URL"
}

parse_address_types() {
    local item part type parts

    for item in "$@"; do
        IFS=',' read -ra parts <<<"$item"
        for part in "${parts[@]}"; do
            part="${part//[[:space:]]/}"
            [[ -n "$part" ]] || continue

            type="$(canonical_address_type "$part")" ||
                die "unknown --address-type '$part' (accepted: p2pkh, p2sh-p2wpkh, p2wpkh, p2tr, or aliases such as legacy, nested-segwit, native-segwit, taproot, bc1q, bc1p)"

            [[ ",$ADDRESS_TYPES," == *",$type,"* ]] ||
                ADDRESS_TYPES="${ADDRESS_TYPES:+$ADDRESS_TYPES,}$type"
        done
    done
}

# ---------------------------------------------------------------------------
# API helpers
# ---------------------------------------------------------------------------

# Rotate the pool so that `start` is first; spreads requests across hosts.
rotated_api_list() {
    local start="$1" i out=""

    for ((i = 0; i < ${#APIS[@]}; i++)); do
        out+="${APIS[$(((start + i) % ${#APIS[@]}))]},"
    done
    printf '%s' "${out%,}"
}

run_api() {
    local start="$1"
    shift
    env "BTCX_API_URL=$(rotated_api_list "$start")" \
        "BTCX_HTTP_TIMEOUT=$TIMEOUT" "$@"
}

# ---------------------------------------------------------------------------
# Input and destination
# ---------------------------------------------------------------------------
read_mnemonic() {
    if [[ -n "$MNEMONIC_FILE" ]]; then
        [[ -r "$MNEMONIC_FILE" ]] || die "cannot read mnemonic file: $MNEMONIC_FILE"

        local mode
        mode="$(stat -c '%a' "$MNEMONIC_FILE" 2>/dev/null || true)"
        if [[ -n "$mode" && "$mode" != "600" && "$mode" != "400" ]]; then
            warn "mnemonic file is mode $mode; consider: chmod 600 $MNEMONIC_FILE"
        fi
        MNEMONIC="$(<"$MNEMONIC_FILE")"
    elif [[ "$MNEMONIC_ARG" == "-" ]]; then
        if [[ -t 0 ]]; then
            printf 'BIP39 mnemonic (input hidden): ' >&2
            IFS= read -rs MNEMONIC || die "failed to read mnemonic"
            printf '\n' >&2
        else
            IFS= read -r MNEMONIC || true
        fi
    else
        MNEMONIC="$MNEMONIC_ARG"
        warn "the mnemonic is on the command line; it can leak through ps and shell history"
        warn "prefer --mnemonic-file or: seed-sweep.sh --mnemonic - --destination <address>"
    fi

    MNEMONIC="$(normalize_mnemonic "${MNEMONIC:-}")"
    [[ -n "$MNEMONIC" ]] || die "no mnemonic supplied"
}

validate_destination() {
    info "Validating destination $DESTINATION ..."

    local report network
    report="$("$SIGN_TX" --check-address "$DESTINATION" --json 2>/dev/null)" ||
        die "invalid destination address: $DESTINATION"

    DEST_TYPE="$(jq -r '.script_type' <<<"$report")"
    DEST_DUST="$(jq -r '.dust_satoshis' <<<"$report")"
    network="$(jq -r '.network' <<<"$report")"

    [[ "$network" == "mainnet" ]] || die "destination must be a mainnet address"
    ((DEST_DUST > 0)) || die "could not determine the destination dust threshold"

    info "Destination: $DESTINATION ($DEST_TYPE, dust $DEST_DUST sats)"
}

check_api_privacy() {
    local endpoint public_count=0

    for endpoint in "${APIS[@]}"; do
        if [[ "$endpoint" != http://127.0.0.1* && "$endpoint" != http://localhost* ]]; then
            warn "querying $endpoint reveals every derived address to that provider"
            public_count=$((public_count + 1))
        fi
    done

    if ((public_count > 0)); then
        warn "use --api with your own Esplora instance if that matters"
    fi
    if ((${#APIS[@]} > 1)); then
        info "Using ${#APIS[@]} API endpoints with rotation and failover"
    fi
}

# ---------------------------------------------------------------------------
# Derivation
# ---------------------------------------------------------------------------
derive_addresses() {
    local name tool json rows combined="" derived_types
    local available=()

    # Derivation tools are coverage, not essentials: skip a missing binary
    # with a warning instead of aborting the scan.
    for name in "${DERIVATION_TOOLS[@]}"; do
        if [[ -x "$BIN_DIR/$name" ]]; then
            available+=("$name")
        else
            warn "derivation tool not found, skipping: $BIN_DIR/$name"
        fi
    done
    ((${#available[@]} > 0)) || die "no derivation tools found in $BIN_DIR"

    info "Deriving $COUNT addresses from each of ${#available[@]} path templates ..."

    for name in "${available[@]}"; do
        tool="$(find_binary "$name")"
        json="$("$tool" --count "$COUNT" --mnemonic "$MNEMONIC")" ||
            die "address derivation failed ($name)"
        [[ -n "$json" ]] || die "$name produced no output"

        # Different builds of the derivation tools describe their output
        # slightly differently: a flat array of address rows, an array of
        # per-template groups with an "addresses" key, or an object that wraps
        # those groups under another key. Normalize all of them to flat rows.
        rows="$(jq -c --arg template "$name" '
        # Array of address rows, array of groups, or an object containing one.
        def groups:
            if type == "array" then
                if length == 0 then []
                elif (.[0] | type) == "object" and (.[0] | has("addresses")) then .
                elif (.[0] | type) == "object" and (.[0] | has("address")) then
                    [ { template: (.[0].template // "unknown"),
                        pattern: (.[0].derivation_pattern // .[0].pattern // .[0].derivation // ""),
                        addresses: . } ]
                elif (.[0] | type) == "array" then
                    [ .[] | { addresses: . } ]
                else [] end
            elif type == "object" then
                if has("addresses") then [ . ]
                elif has("templates") then (.templates | groups)
                elif has("address") then
                    [ { template: (.template // "unknown"),
                        pattern: (.derivation_pattern // .pattern // .derivation // ""),
                        addresses: [ . ] } ]
                elif ([ .[] | select(type == "object" and has("addresses")) ] | length) > 0 then
                    [ to_entries[]
                      | select(.value | type == "object" and has("addresses"))
                      | (.value + { template: (.value.template // .key) }) ]
                else
                    [ .[] | select(type == "array") | { addresses: . } ]
                    | map(select(.addresses | length > 0))
                end
            elif type == "null" then []
            else [] end;

        # Normalize the many names builds use for the four address types. Some
        # builds put a description on each row ("Native SegWit P2WPKH") while
        # the group carries the canonical name, so match on the feature words.
        def canonical_type:
            (. // "" | tostring | ascii_downcase
             | gsub("[^a-z0-9]+"; "-")
             | sub("^-+"; "") | sub("-+$"; "")) as $t
            | if $t == "" then null
              elif ($t | test("taproot|p2tr|bech32m|bip86|bc1p|witness-v1"))
                  then "p2tr"
              elif ($t == "p2sh" or $t == "3"
                    or (($t | test("p2sh|nested"))
                        and ($t | test("p2wpkh|segwit|witness"))))
                  then "p2sh-p2wpkh"
              elif ($t | test("p2wpkh|native-segwit|bech32|bip84|bc1q|witness-v0|witness"))
                  then "p2wpkh"
              elif ($t | test("p2pkh|legacy|bip44|pubkey"))
                  then "p2pkh"
              else null end;

        # Some builds omit the type on each row; the address itself (and the
        # derivation path) still identifies it unambiguously.
        def type_from_address:
            if type == "string" then
                ascii_downcase as $a
                | if ($a | startswith("bc1p")) then "p2tr"
                  elif ($a | startswith("bc1q")) then "p2wpkh"
                  elif ($a | startswith("3")) then "p2sh-p2wpkh"
                  elif ($a | startswith("1")) then "p2pkh"
                  else null end
            else null end;

        def type_from_path:
            if type == "string" then
                ascii_downcase
                | if test("m/86") then "p2tr"
                  elif test("m/84") then "p2wpkh"
                  elif test("m/49") then "p2sh-p2wpkh"
                  elif test("m/44") then "p2pkh"
                  else null end
            else null end;

        def row_type($row; $group):
            (($row.script_type // $row.address_type // $row.addr_type // $row.addressType
              // $row.addrType // $row.script_type // $row.scriptType
              // $row.type // $row.kind
              // $group.script_type // $group.address_type // $group.addr_type // $group.addressType
              // $group.addrType // $group.script_type // $group.scriptType
              // $group.type // $group.kind) | canonical_type)
            // ($row.address | type_from_address)
            // (($row.derivation // $row.path // $row.pattern
                // $group.pattern // $group.template // "") | type_from_path)
            | canonical_type;

        def flatten_tool($name):
            [ (groups)[] as $group
              | $group.addresses[] as $row
              | { template: ($row.template // $name),
                  address_type: row_type($row; $group),
                  pattern: ($row.derivation_pattern // $row.pattern // $group.derivation_pattern // $group.pattern // ""),
                  index: $row.index,
                  path: ($row.derivation // $row.path),
                  address: $row.address,
                  wif: ($row.private_key_wif // $row.wif) } ];

        flatten_tool($template)
    ' <<<"$json")" || die "failed to parse $name output: $(json_shape "$json")"

        if [[ "$rows" == "[]" ]]; then
            warn "$name produced no addresses; skipping it"
            continue
        fi

        combined+="$rows"$'\n'
    done

    DERIVATION_JSON="$(jq -s '
        def dedupe_addresses:
            reduce .[] as $row ([];
                if any(.[]; .address == $row.address) then .
                else . + [$row]
                end);
        (add // []) | dedupe_addresses
    ' <<<"$combined")" || die "failed to merge derivation output"

    unset MNEMONIC

    derived_types="$(jq -r '[.[].address_type // "unknown"] | unique | join(", ")' \
        <<<"$DERIVATION_JSON")" || derived_types="unknown"

    if [[ -n "$ADDRESS_TYPES" ]]; then
        info "Address type filter: $ADDRESS_TYPES"
        DERIVATION_JSON="$(jq --arg types "$ADDRESS_TYPES" '
            ($types | split(",")) as $wanted
            | map(select(.address_type as $type | $wanted | index($type)))
        ' <<<"$DERIVATION_JSON")" || die "failed to filter derivation output"
    fi

    TOTAL_UNIQUE="$(jq 'length' <<<"$DERIVATION_JSON")"
    if ((TOTAL_UNIQUE == 0)); then
        if [[ -n "$ADDRESS_TYPES" ]]; then
            die "no derived addresses match --address-type $ADDRESS_TYPES (derived types: $derived_types)"
        fi
        die "derivation produced no addresses"
    fi

    # Public-only rows: template, type, path, address.
    jq -r '.[] | [.template, .address_type, .path, .address] | join("\u001f")' \
        <<<"$DERIVATION_JSON" >"$WORK_DIR/addresses.tsv"

    info "Checking $TOTAL_UNIQUE unique addresses, stopping at the first funded one ..."
}

# ---------------------------------------------------------------------------
# Scan
# ---------------------------------------------------------------------------
scan_for_funds() {
    local template address_type path address utxos reason attempt delay_total delay_s

    SCAN_FAILURES=0
    CHECKED=0
    FUNDED_ADDRESS=""
    FUNDED_TYPE=""
    FUNDED_TEMPLATE=""
    FUNDED_PATH=""
    FUNDED_WIF=""
    FUNDED_UTXOS=""

    # Random starting host, so parallel runs do not all hit the same one.
    REQUEST_NO=$((RANDOM % ${#APIS[@]}))

    while IFS=$'\x1f' read -r template address_type path address; do
        [[ -n "$address" ]] || continue

        # fetch-utxos retries 429/5xx itself; retry once more here.
        utxos=""
        for attempt in 1 2; do
            if utxos="$(run_api "$REQUEST_NO" "$FETCH_UTXOS" --address "$address" 2>"$WORK_DIR/fetch.err")"; then
                break
            fi
            utxos=""
            if ((attempt < 2)); then
                sleep 3
            fi
        done
        REQUEST_NO=$((REQUEST_NO + 1))

        if [[ -z "$utxos" ]]; then
            SCAN_FAILURES=$((SCAN_FAILURES + 1))
            reason="$(tr '\n\t' '  ' <"$WORK_DIR/fetch.err" | sed -e 's/  */ /g' -e 's/ $//')"
            warn "could not query $address (${path:-?}): ${reason:-request failed}"
            continue
        fi

        # An error envelope is not "no funds"; surface it as a failed query.
        if jq -e '(type != "array" and type != "object")
                  or (type == "object" and has("error"))' \
            >/dev/null 2>&1 <<<"$utxos"; then
            SCAN_FAILURES=$((SCAN_FAILURES + 1))
            reason="$(jq -r 'if type == "object" then (.error | tostring) else tostring end' \
                <<<"$utxos" 2>/dev/null || true)"
            warn "could not query $address (${path:-?}): ${reason:-unexpected response}"
            continue
        fi

        if ! utxos="$(normalize_utxos "$utxos" 2>"$WORK_DIR/fetch.err")"; then
            SCAN_FAILURES=$((SCAN_FAILURES + 1))
            reason="$(tr '\n\t' '  ' <"$WORK_DIR/fetch.err" | sed -e 's/  */ /g' -e 's/ $//')"
            warn "could not parse UTXOs for $address (${path:-?}): ${reason:-invalid JSON}"
            continue
        fi

        CHECKED=$((CHECKED + 1))

        if [[ "$(jq 'length' <<<"$utxos")" != "0" ]]; then
            info "$(printf '  %-20s %-45s FUNDED' "${path:-?}" "$address")"
            FUNDED_ADDRESS="$address"
            FUNDED_TYPE="$address_type"
            FUNDED_TEMPLATE="$template"
            FUNDED_PATH="$path"
            FUNDED_UTXOS="$utxos"
            FUNDED_WIF="$(jq -r --arg addr "$address" \
                '.[] | select(.address == $addr) | .wif' <<<"$DERIVATION_JSON")"
            break
        fi

        info "$(printf '  %-20s %-45s empty' "${path:-?}" "$address")"

        if ((DELAY_MS > 0)); then
            delay_total=$((DELAY_MS + RANDOM % (DELAY_MS / 2 + 1)))
            printf -v delay_s '%d.%03d' $((delay_total / 1000)) $((delay_total % 1000))
            sleep "$delay_s"
        fi
    done <"$WORK_DIR/addresses.tsv"

    unset DERIVATION_JSON
}

stop_if_unfunded() {
    if [[ -z "$FUNDED_ADDRESS" ]]; then
        if ((SCAN_FAILURES > 0)); then
            info "No funded address found, but $SCAN_FAILURES address(es) could not be queried."
            info "Re-run with --api pointing at a healthy Esplora instance."
            exit 4
        fi
        info "No funds found in $CHECKED addresses across $TOTAL_UNIQUE unique addresses."
        exit 0
    fi

    [[ -n "$FUNDED_WIF" ]] || die "internal error: no key found for $FUNDED_ADDRESS"
}

inspect_funded_address() {
    UTXO_COUNT="$(jq 'length' <<<"$FUNDED_UTXOS")"
    TOTAL_IN="$(jq '[.[].value] | add' <<<"$FUNDED_UTXOS")"
    UNCONFIRMED="$(jq '[.[] | select(.status.confirmed == false)] | length' <<<"$FUNDED_UTXOS")"

    info ""
    info "FUNDED ADDRESS FOUND (scan stopped here)"
    info "  template : $FUNDED_TEMPLATE"
    info "  path     : ${FUNDED_PATH:-?}"
    info "  address  : $FUNDED_ADDRESS ($FUNDED_TYPE)"
    info "  outputs  : $UTXO_COUNT unspent, $TOTAL_IN sats ($(format_btc "$TOTAL_IN") BTC)"
    if ((UNCONFIRMED > 0)); then
        warn "$UNCONFIRMED output(s) are unconfirmed; the sweep spends them as-is"
    fi

    if [[ "$FUNDED_ADDRESS" == "$DESTINATION" ]]; then
        die "destination is the funded address; choose a different address"
    fi

    if ((TOTAL_IN <= DEST_DUST)); then
        info "Balance is at or below the dust threshold ($DEST_DUST sats); not worth sweeping."
        exit 3
    fi
}

# ---------------------------------------------------------------------------
# Fee rate
# ---------------------------------------------------------------------------
choose_fee_rate() {
    if [[ -n "$FEE_RATE" ]]; then
        RATE="$FEE_RATE"
        info "Using fee rate: $RATE sat/vB (from --fee-rate)"
        return
    fi

    local estimate
    estimate="$(run_api "$REQUEST_NO" "$ESTIMATE_FEE" --blocks "$FEE_TARGET" 2>/dev/null || true)"
    RATE="$(sed -n 's/.*: \([0-9][0-9.]*\) sat\/vByte.*/\1/p' <<<"$estimate" | head -1)"

    if [[ -n "$RATE" ]]; then
        info "Using fee rate: $RATE sat/vB (estimate for $FEE_TARGET blocks)"
    else
        RATE=2
        warn "fee estimation unavailable; falling back to $RATE sat/vB"
    fi
}

clamp_fee_rate() {
    local below_one
    below_one="$(awk -v r="$RATE" 'BEGIN { print (r < 1) }')"
    if [[ "$below_one" == "1" ]]; then
        warn "fee rate $RATE sat/vB is below the 1 sat/vB relay minimum; using 1"
        RATE=1
    fi
}

# ---------------------------------------------------------------------------
# Transaction building
# ---------------------------------------------------------------------------
build_unsigned_tx() {
    local amount="$1"
    jq --arg dest "$DESTINATION" --argjson amount "$amount" \
        '{inputs: map({txid, vout}), outputs: [{address: $dest, amount: $amount}]}' \
        <<<"$FUNDED_UTXOS" | "$CREATE_TX"
}

sign_unsigned_tx() {
    local unsigned="$1" payload

    # The WIF is substituted after jq exits, so it never appears in another
    # process's argv (ps / /proc/<pid>/cmdline).
    payload="$(jq -n --arg hex "$unsigned" --arg addr "$FUNDED_ADDRESS" \
        --argjson utxos "$FUNDED_UTXOS" '
        {
            unsigned_tx_hex: $hex,
            inputs: ($utxos | map({
                private_key_wif: "__BTCX_WIF__",
                address: $addr,
                amount: .value
            }))
        }')" || return 1

    payload="${payload//__BTCX_WIF__/$FUNDED_WIF}"
    printf '%s' "$payload" | "$SIGN_TX" --json
}

# Rough virtual size; only used to choose a provisional output amount.
# The exact size comes from the first signed transaction.
estimate_vsize() {
    local in_size out_size

    case "$FUNDED_TYPE" in
        p2pkh) in_size=148 ;;
        p2sh-p2wpkh) in_size=91 ;;
        p2wpkh) in_size=68 ;;
        p2tr) in_size=58 ;;
        *) in_size=148 ;;
    esac

    case "$DEST_TYPE" in
        p2pkh) out_size=34 ;;
        p2sh) out_size=32 ;;
        p2wpkh) out_size=31 ;;
        p2tr) out_size=43 ;;
        *) out_size=34 ;;
    esac

    printf '%d' $((11 + UTXO_COUNT * in_size + out_size))
}

sign_sweep_tx() {
    ESTIMATED_FEE="$(fee_for "$(estimate_vsize)" "$RATE")"
    OUT=$((TOTAL_IN - ESTIMATED_FEE))
    ((OUT >= DEST_DUST)) || die "balance too small to cover the fee at $RATE sat/vB"

    # Sign, measure the exact vsize, then re-sign with the exact fee. ECDSA
    # signature length can move by a byte or two, so repeat until stable.
    local attempt
    for attempt in 1 2 3 4 5 6; do
        UNSIGNED="$(build_unsigned_tx "$OUT")" || die "failed to build the transaction"
        SIGNED_JSON="$(sign_unsigned_tx "$UNSIGNED")" || die "failed to sign the transaction"

        if [[ "$(jq -r '.input_count' <<<"$SIGNED_JSON")" != "$UTXO_COUNT" ]]; then
            die "signed transaction has the wrong number of inputs"
        fi

        VSIZE="$(jq -r '.virtual_size' <<<"$SIGNED_JSON")"
        FEE="$(fee_for "$VSIZE" "$RATE")"
        ((FEE > 0)) || die "computed fee is zero"

        FINAL_OUT=$((TOTAL_IN - FEE))
        ((FINAL_OUT >= DEST_DUST)) ||
            die "after fees the output would be $FINAL_OUT sats, below the $DEST_DUST sat dust limit"

        if ((FINAL_OUT == OUT)); then
            return 0
        fi
        OUT="$FINAL_OUT"
    done

    die "fee calculation did not converge after 6 attempts"
}

check_max_fee() {
    MAX_FEE=$((TOTAL_IN * MAX_FEE_PERCENT / 100))
    if ((FEE > MAX_FEE)); then
        info "Fee $FEE sats exceeds --max-fee-percent $MAX_FEE_PERCENT% of $TOTAL_IN sats ($MAX_FEE sats); refusing to broadcast."
        exit 3
    fi
}

verify_signed_tx() {
    # Independent checks before anything leaves the host.
    jq -e --arg dest "$DESTINATION" \
        --arg spend_type "$FUNDED_TYPE" \
        --argjson utxos "$FUNDED_UTXOS" \
        --argjson total "$TOTAL_IN" \
        --argjson fee "$FEE" \
        --argjson dust "$DEST_DUST" \
        --argjson max_percent "$MAX_FEE_PERCENT" \
        --argjson rate "$RATE" '
        (.input_count == ($utxos | length))
        and (.output_count == 1)
        and (.outputs[0].address == $dest)
        and (.outputs[0].value_satoshis == ($total - $fee))
        and (.fee_satoshis == $fee)
        and (.input_total_satoshis == $total)
        and (.outputs[0].value_satoshis >= $dust)
        and (.fee_satoshis <= (($total * $max_percent / 100) | floor))
        and (.fee_satoshis >= ((.virtual_size * $rate) + 0.999999 | floor))
        and ((.inputs | map(.transaction_id + ":" + (.output_index | tostring) + ":" + (.value_satoshis | tostring)) | sort)
             == ($utxos | map(.txid + ":" + (.vout | tostring) + ":" + (.value | tostring)) | sort))
        and ((.inputs | map(.script_type) | unique | length) == 1)
        and ((.inputs[0].script_type) == $spend_type)
    ' <<<"$SIGNED_JSON" >/dev/null ||
        die "signed transaction failed local verification; nothing was broadcast"
}

# ---------------------------------------------------------------------------
# Output
# ---------------------------------------------------------------------------
print_summary() {
    info ""
    info "Sweep transaction"
    info "  txid    : $TXID"
    info "  inputs  : $UTXO_COUNT ($FUNDED_TYPE)"
    info "  output  : $DESTINATION"
    info "  value   : $FINAL_OUT sats ($(format_btc "$FINAL_OUT") BTC)"
    info "  fee     : $FEE sats at $RATE sat/vB (vsize $VSIZE)"
    info "  fee %   : $(awk -v f="$FEE" -v t="$TOTAL_IN" 'BEGIN { printf "%.2f", (f * 100) / t }')% of the swept amount"
    info "  weight  : $(jq -r '.weight' <<<"$SIGNED_JSON") WU"
    info ""
}

write_report() {
    [[ -n "$REPORT_FILE" ]] || return 0

    local broadcast=false
    if [[ "$DRY_RUN" != true ]]; then
        broadcast=true
    fi

    jq --indent 4 -n --arg template "$FUNDED_TEMPLATE" --arg path "$FUNDED_PATH" \
        --arg address "$FUNDED_ADDRESS" --arg script_type "$FUNDED_TYPE" \
        --arg destination "$DESTINATION" --arg signed_tx "$SIGNED_HEX" \
        --argjson total_in "$TOTAL_IN" --argjson sweep "$FINAL_OUT" \
        --argjson fee "$FEE" --argjson vsize "$VSIZE" --arg txid "$TXID" \
        --argjson utxos "$FUNDED_UTXOS" --argjson broadcast "$broadcast" \
        '{
            template: $template,
            derivation: $path,
            address: $address,
            script_type: $script_type,
            destination: $destination,
            utxo_count: ($utxos | length),
            swept_satoshis: $total_in,
            output_satoshis: $sweep,
            fee_satoshis: $fee,
            fee_rate_satoshis_per_vbyte: ($fee / $vsize),
            transaction_id: $txid,
            broadcast: $broadcast,
            signed_transaction_hex: $signed_tx
        }' >"$REPORT_FILE" || warn "could not write report to $REPORT_FILE"

    info "Report written to $REPORT_FILE"
}

# ---------------------------------------------------------------------------
# Broadcast
# ---------------------------------------------------------------------------
broadcast_sweep() {
    info "Broadcasting ..."

    local out txid
    out="$(run_api "$REQUEST_NO" "$BROADCAST_TX" --transaction-hex "$SIGNED_HEX")" || die "broadcast failed"
    txid="$(sed -n 's/^Transaction ID (txid): //p' <<<"$out" | head -1)"

    if [[ "$txid" != "$TXID" ]]; then
        die "node returned txid '$txid' but the local transaction is '$TXID'; check the explorer before retrying"
    fi

    info "Broadcast OK: $TXID"
    info "  https://blockstream.info/tx/$TXID"
    info ""
    info "Scanning stopped at the first funded address, as requested."
}

# ---------------------------------------------------------------------------
# Main
# ---------------------------------------------------------------------------
main() {
    parse_args "$@"
    validate_options
    parse_api_pool
    parse_address_types "${REQUESTED_TYPES[@]}"

    require_tool jq
    require_tool awk
    require_tool sed
    require_tool tr

    CREATE_TX="$(find_binary create-tx)"
    FETCH_UTXOS="$(find_binary fetch-utxos)"
    SIGN_TX="$(find_binary sign-tx)"
    BROADCAST_TX="$(find_binary broadcast-tx)"
    ESTIMATE_FEE="$(find_binary estimate-fee)"

    read_mnemonic
    validate_destination
    check_api_privacy

    WORK_DIR="$(mktemp -d "./.btcx-sweep.XXXXXX")"
    chmod 700 "$WORK_DIR"
    trap 'rm -rf "$WORK_DIR"' EXIT INT TERM

    derive_addresses
    scan_for_funds
    stop_if_unfunded
    inspect_funded_address
    choose_fee_rate
    clamp_fee_rate
    sign_sweep_tx
    check_max_fee

    SIGNED_HEX="$(jq -r '.signed_transaction_hex' <<<"$SIGNED_JSON")"
    TXID="$(jq -r '.transaction_id' <<<"$SIGNED_JSON")"

    verify_signed_tx
    print_summary
    write_report

    if [[ "$DRY_RUN" == true ]]; then
        info "DRY RUN: transaction was signed but not broadcast."
        printf '%s\n' "$SIGNED_HEX"
        exit 3
    fi

    broadcast_sweep
}

main "$@"
