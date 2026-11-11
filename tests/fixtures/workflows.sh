# The fake `workflows` command of the tests: `sh workflows.sh <dir> list --json` prints `<dir>/list.json`, and
# `sh workflows.sh <dir> show <run> --json` prints `<dir>/show-<run>.json`, with `@HOME@` replaced by `$HOME`.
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
show) file=$dir/show-$2.json ;;
*) file= ;;
esac

if [ ! -f "$file" ]; then
	echo "workflows: no run $2" >&2
	exit 1
fi

sed "s|@HOME@|$HOME|g" "$file"
