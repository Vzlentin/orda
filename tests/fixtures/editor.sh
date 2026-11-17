# The fake editor of the tests: `sh editor.sh <file>` appends a line to its last argument, and appends its directory and
# its arguments to `$HOME/editor.log`. When `$HOME/editor.in` exists, it copies its last argument to `$HOME/editor.out`
# instead, then puts the text of `$HOME/editor.in` in it.

echo "$(pwd -P) $*" >>"$HOME/editor.log"

for last in "$@"; do :; done
if [ -f "$HOME/editor.in" ]; then
	cp "$last" "$HOME/editor.out"
	cp "$HOME/editor.in" "$last"
else
	echo "// edited" >>"$last"
fi
