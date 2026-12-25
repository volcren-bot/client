#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname -- "${BASH_SOURCE[0]}")/.."
config=tools/stylua.toml

plugins=../../plugins
dirs=(.)
if [[ -d $plugins ]]; then dirs+=("$plugins"); fi
fix=0
for arg in "$@"; do
	case "$arg" in
	--fix) fix=1 ;;
	*) echo "unknown option: $arg" >&2; exit 2 ;;
	esac
done

if ((fix)); then
	stylua --config-path "$config" "${dirs[@]}"
else
	stylua --config-path "$config" --check "${dirs[@]}"
fi

diagnostics=$(luau-analyze "${dirs[@]}" 2>&1 | sed "s#^$PWD/#./#; s#^$(realpath -m "$plugins")/#$plugins/#" | grep -E '^\S+\([0-9]+,[0-9]+\): ' | sort -u || true)
if [[ -n "$diagnostics" ]]; then
	echo "$diagnostics"
	exit 1
fi
