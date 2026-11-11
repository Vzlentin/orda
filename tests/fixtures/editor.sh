# The fake editor of the tests: `sh editor.sh <file>` appends a line to its last argument, and appends its directory and
# its arguments to `$HOME/editor.log`.

echo "$(pwd -P) $*" >>"$HOME/editor.log"

for last in "$@"; do :; done
echo "// edited" >>"$last"
