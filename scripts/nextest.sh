#!/bin/sh
# Workspace tests for `hkit verify` and local runs.
#
# Agent shells already run inside a macOS Seatbelt sandbox, which cannot apply a
# second one. The autoresearch suites need their own, so there they are NOT RUN
# here (and never reported as passed). The required CI `test` check runs the whole
# workspace on macOS. Everywhere else nothing is excluded.
set -eu

nested=0
if [ -x /usr/bin/sandbox-exec ]; then
  rc=0
  # Same profile as NESTED_PROBE_PROFILE in hkit: a pure allow-default profile can
  # still apply inside an agent sandbox, so the probe needs the deny rule.
  /usr/bin/sandbox-exec -p '(version 1)(allow default)(deny file-write* (literal "/private/var/empty/hkit-nested-probe"))' /usr/bin/true >/dev/null 2>&1 || rc=$?
  # 71 is "already sandboxed". Any other failure runs everything, fail-closed.
  [ "$rc" -eq 71 ] && nested=1
fi

if [ "$nested" -eq 1 ]; then
  echo "NOT RUN inside a sandbox: tests autoresearch_frozen, autoresearch_isolation (CI runs them on macOS)" >&2
  exec cargo nextest run --workspace \
    -E 'not (binary(autoresearch_frozen) | binary(autoresearch_isolation))' "$@"
fi
exec cargo nextest run --workspace "$@"
