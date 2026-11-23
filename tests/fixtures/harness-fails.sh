#!/bin/sh
# The `harness` of a test that serves no host: it prints `no harness` on stderr and exits 1, so the start of a host
# fails at once.

echo 'no harness' >&2
exit 1
