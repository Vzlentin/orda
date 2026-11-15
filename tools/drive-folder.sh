#!/bin/sh
# The folders of a drive: `drive-folder.sh open <run>` makes them, and `drive-folder.sh close <run> passed|failed`
# removes them. <run> is the ID of the workflows run, made of letters, digits, `_` and `-` only.
#
# S is `${XDG_STATE_HOME:-~/.local/state}/workflows/runs/<run>/drive`, in the folder of the run, and holds the state of
# the drive. T is `/tmp/drive-<run>`: it takes the socket of `term.py`, and `T/state` links to `S/state`, so that the
# sockets under the state of the drive keep a short path (104 bytes at most on macOS). `open` prints S, then T.
#
# `close` always removes T. On `passed` it keeps only the answers of the tester (`S/answer-*.md`), and on `failed` it
# keeps all of S. Then it prints the path of each answer file that is left. Both paths come from <run> only.
set -eu

usage() {
	echo "usage: drive-folder.sh open <run> | close <run> passed|failed" >&2
	exit 2
}

[ $# -ge 2 ] || usage
command=$1
run=$2
case $run in
'' | *[!0-9A-Za-z_-]*)
	echo "drive-folder.sh: the run ID '$run' has a character other than a letter, a digit, _ or -" >&2
	exit 2
	;;
esac

S=${XDG_STATE_HOME:-$HOME/.local/state}/workflows/runs/$run/drive
T=/tmp/drive-$run

case $command in
open)
	[ $# -eq 2 ] || usage
	mkdir -p "$S/state" "$T"
	ln -sfn "$S/state" "$T/state"
	printf '%s\n%s\n' "$S" "$T"
	;;
close)
	[ $# -eq 3 ] || usage
	case $3 in
	passed | failed) ;;
	*) usage ;;
	esac
	rm -rf "$T"
	[ -d "$S" ] || exit 0
	if [ "$3" = passed ]; then
		find "$S" -mindepth 1 -maxdepth 1 ! -name 'answer-*.md' -exec rm -rf {} +
	fi
	find "$S" -mindepth 1 -maxdepth 1 -name 'answer-*.md' | sort
	;;
*)
	usage
	;;
esac
