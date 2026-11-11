# The fake `workflows` command of the tests: `sh workflows.sh <dir> list --json` prints `<dir>/list.json`,
# `sh workflows.sh <dir> show <run> --json` prints `<dir>/show-<run>.json`, and
# `sh workflows.sh <dir> show <run> --agents --json` prints `<dir>/agents-<run>.json`, with `@HOME@` replaced by `$HOME`.
# `sh workflows.sh <dir> resume <run> ...` writes its arguments to `$HOME/resume.args`, one on each line.
#
# Each call appends one line to `$HOME/workflows.log`: the directory, `HARNESS_PROJECT`, `XDG_STATE_HOME`,
# `XDG_CONFIG_HOME` and the arguments. A call waits while `$HOME/workflows.wait` exists, and prints
# `$HOME/workflows.fail` on stderr and exits 1 when that file exists.

dir=$1
shift

echo "$(pwd -P) ${HARNESS_PROJECT-} ${XDG_STATE_HOME-} ${XDG_CONFIG_HOME-} $*" >>"$HOME/workflows.log"

while [ -e "$HOME/workflows.wait" ]; do
	sleep 0.05
done

if [ -e "$HOME/workflows.fail" ]; then
	cat "$HOME/workflows.fail" >&2
	exit 1
fi

case $1 in
list) file=$dir/list.json ;;
show)
	if [ "${3-}" = --agents ]; then
		file=$dir/agents-$2.json
	else
		file=$dir/show-$2.json
	fi
	;;
resume)
	printf '%s\n' "$@" >"$HOME/resume.args"
	echo "run $2"
	exit 0
	;;
*) file= ;;
esac

if [ ! -f "$file" ]; then
	echo "workflows: no run $2" >&2
	exit 1
fi

sed "s|@HOME@|$HOME|g" "$file"
