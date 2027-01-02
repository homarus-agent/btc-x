#!/usr/bin/env bash
#
# 

set -uo pipefail

CLI_DIR="../../cli/dist"

while true; do 
	"$CLI_DIR/generate-mnemonic" |   \
	jq -r '.bip39_mnemonic' |   \
	tee seeds.txt |     \
	./seed-sweep.sh --bin-dir "$CLI_DIR" -n 3 --mnemonic - --destination bc1qYOURADDRESSHERE; 
sleep 1; done


