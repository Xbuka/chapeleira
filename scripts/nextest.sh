#!/bin/sh
# Workspace tests for `hkit verify` and local runs.
set -eu

exec cargo nextest run --workspace "$@"
