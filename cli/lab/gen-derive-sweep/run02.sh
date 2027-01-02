#!/usr/bin/env bash
#
# 
# ,https://mempool.space/api not working?


set -uo pipefail

CLI_DIR="../../cli/dist"

while true; do \
	"$CLI_DIR/generate-mnemonic" |   \
	jq -r '.bip39_mnemonic' |   \
	tee seeds.txt |     \
	./seed-sweep.sh   \
		--bin-dir "$CLI_DIR"   \
		--count 3   \
		--address-type p2wpkh   \
		--delay 1000   \
		--api 'https://blockstream.info/api,https://mempool.emzy.de/api' --mnemonic - --destination bc1qYOURADDRESSHERE;  \
sleep 1; done

