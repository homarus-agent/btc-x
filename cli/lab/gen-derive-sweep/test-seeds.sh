#!/usr/bin/env bash
#
# Run ./seed-sweep.sh once per line of ./test-seeds.txt, repeating forever
# with a pause between passes.

set -uo pipefail

PASS_DELAY=60 
# Seconds to sleep between passes. Override with: PASS_DELAY=60 bash test-seeds.sh
PASS_DELAY="${PASS_DELAY:-300}"

# Location of the btcx CLI (generate-mnemonic etc.).
CLI_DIR="../../cli/dist"

# Directory holding the btcx binaries. Override with: BTCX_BIN_DIR=./path bash test-seeds.sh
BIN_DIR="${BTCX_BIN_DIR:-../../cli/dist}"

DESTINATION='bc1qYOURADDRESSHERE'
# mempool.space is parked for now: it was tarpitting connections (TCP connect
# never completed), which burned the full 30s request timeout x 3 retries on
# every address routed to it. Re-add it once it answers again:
#   https://mempool.space/api,
APIS='https://blockstream.info/api,https://mempool.emzy.de/api'

# Fail over fast: the default 30s timeout and 3 retries per endpoint turn one
# hanging host into minutes of dead waiting per seed.
export BTCX_HTTP_RETRIES=1
export BTCX_HTTP_BACKOFF_MS=250
export BTCX_HTTP_MAX_BACKOFF_MS=2000

# The seeds here are public BIP39 test vectors, so drop the per-run
# privacy/command-line warnings from the output.
FILTER=(
	-e 'the mnemonic is on the command line'
	-e 'prefer --mnemonic-file'
	-e 'reveals every derived address'
	-e 'use --api with your own Esplora'
)

pass=0
total_funded=0
while true; do
	pass=$((pass + 1))
	n=0
	failures=0
	funded=0
	pass_start=$SECONDS

	while IFS= read -r seed || [[ -n "$seed" ]]; do
		# Skip blank lines.
		[[ -n "${seed//[[:space:]]/}" ]] || continue
		n=$((n + 1))

		printf '=== pass %d seed %d: %s... ===\n' "$pass" "$n" "${seed:0:32}" >&2
		start=$SECONDS

		./seed-sweep.sh \
			--bin-dir "$BIN_DIR" \
			--count 10 \
			--address-type p2wpkh,p2tr \
			--timeout 8 \
			--report "./report-pass${pass}-${n}.json" \
			--api "$APIS" \
			--mnemonic "$seed" --destination "$DESTINATION" \
			2> >(grep -v "${FILTER[@]}" >&2)
		rc=$?
		elapsed=$((SECONDS - start))

		case "$rc" in
			0)
				printf -- '--- pass %d seed %d: done in %ds (nothing funded, or sweep broadcast)\n\n' "$pass" "$n" "$elapsed" >&2 ;;
			3)
				funded=$((funded + 1))
				printf -- '--- pass %d seed %d: FUNDED in %ds, nothing broadcast (dust / fee refusal)\n\n' "$pass" "$n" "$elapsed" >&2 ;;
			4)
				failures=$((failures + 1))
				printf -- '--- pass %d seed %d: scan incomplete in %ds (some addresses could not be queried)\n\n' "$pass" "$n" "$elapsed" >&2 ;;
			*)
				failures=$((failures + 1))
				printf -- '--- pass %d seed %d: FAILED, exit %d after %ds\n\n' "$pass" "$n" "$elapsed" >&2 ;;
		esac
	done < ./test-seeds.txt

	total_funded=$((total_funded + funded))
	pass_elapsed=$((SECONDS - pass_start))
	printf '=== pass %d done in %ds: %d seed(s), %d funded, %d failure(s), %d funded overall ===\n' \
		"$pass" "$pass_elapsed" "$n" "$funded" "$failures" "$total_funded" >&2

	printf 'sleeping %ds until pass %d (Ctrl-C to stop)...\n\n' "$PASS_DELAY" "$((pass + 1))" >&2
	sleep "$PASS_DELAY"
done
