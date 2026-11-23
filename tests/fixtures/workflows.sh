# The fake `workflows` command of the tests: `sh workflows.sh <dir> list --json` prints `<dir>/list.json`, and
# `sh workflows.sh <dir> show <run> --json` prints `<dir>/show-<run>.json`, with `@HOME@` replaced by `$HOME` and
# `@STATE@` by `$XDG_STATE_HOME`.
# `sh workflows.sh <dir> log <run> <name>` prints `<dir>/log-<run>-<name>.txt`, with each `/` of the name as `_`, or
# exits 2 with `workflows: no step|call <name> in <run>` when that file does not exist.
# `sh workflows.sh <dir> resume <run> ...` writes its arguments to `$HOME/resume.args`, one on each line.
# `sh workflows.sh <dir> land <run> ...` writes its arguments to `$HOME/land.args`, one on each line.
# `sh workflows.sh <dir> outline --json` prints `<dir>/outline.json`, and `sh workflows.sh <dir> outline <workflow> --json`
# prints `<dir>/outline-<workflow>.json`.
# `sh workflows.sh <dir> <workflow> --background --json ...` starts a run: it writes its arguments to
# `$HOME/start.args`, one on each line, and its stdin to `$HOME/start.stdin`, and prints `run <id>` and the outcome line
# of a run that started, with the directory of the call as its repository, or `$HOME/start.json` when that file exists.
# `outline` and a start write the files of `.workflows` of their directory to `$HOME/<outline or start>.files`, each
# path on a line, then its text.
#
# Each call appends one line to `$HOME/workflows.log`: the directory, `HARNESS_HOST`, `XDG_STATE_HOME`,
# `XDG_CONFIG_HOME` and the arguments. A call waits while `$HOME/workflows.wait` exists, and prints
# `$HOME/workflows.fail` on stderr and exits 1 when that file exists.

dir=$1
shift

echo "$(pwd -P) ${HARNESS_HOST-} ${XDG_STATE_HOME-} ${XDG_CONFIG_HOME-} $*" >>"$HOME/workflows.log"

while [ -e "$HOME/workflows.wait" ]; do
	sleep 0.05
done

if [ -e "$HOME/workflows.fail" ]; then
	cat "$HOME/workflows.fail" >&2
	exit 1
fi

# Writes the files of `.workflows` of the directory to `$HOME/$1.files`.
files() {
	find .workflows -type f 2>/dev/null | sort | while read -r path; do
		echo "$path"
		cat "$path"
	done >"$HOME/$1.files"
}

case $1 in
list) file=$dir/list.json ;;
outline)
	files outline
	if [ "${2-}" = --json ]; then
		file=$dir/outline.json
	else
		file=$dir/outline-$2.json
	fi
	;;
show) file=$dir/show-$2.json ;;
log)
	file=$dir/log-$2-$(printf '%s' "$3" | tr / _).txt
	if [ ! -f "$file" ]; then
		echo "workflows: no step|call $3 in $2" >&2
		exit 2
	fi
	;;
resume)
	printf '%s\n' "$@" >"$HOME/resume.args"
	echo "run $2"
	exit 0
	;;
land)
	printf '%s\n' "$@" >"$HOME/land.args"
	exit 0
	;;
*)
	if [ "${2-}" = --background ]; then
		files start
		printf '%s\n' "$@" >"$HOME/start.args"
		cat >"$HOME/start.stdin"
		echo "run 20261111T120000-0a1b2c3d"
		if [ -e "$HOME/start.json" ]; then
			cat "$HOME/start.json"
		else
			echo "{\"runId\":\"20261111T120000-0a1b2c3d\",\"state\":\"running\",\"follow\":\"started\",\"workflow\":\"$1\",\"repository\":\"$PWD\"}"
		fi
		exit 0
	else
		file=
	fi
	;;
esac

if [ ! -f "$file" ]; then
	echo "workflows: no run $2" >&2
	exit 1
fi

sed -e "s|@HOME@|$HOME|g" -e "s|@STATE@|${XDG_STATE_HOME-}|g" "$file"
