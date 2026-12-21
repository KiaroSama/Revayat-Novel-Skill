#!/usr/bin/env bash
set -euo pipefail

can_deploy() {
  [[ "$1" == workflow_dispatch && "$2" == refs/heads/main &&
     "$3" == "$4/.github/workflows/ci.yml@refs/heads/main" &&
     ( "$5" == success || "$5" == failure ) && "$6" == success && "$7" == false ]]
}

if [[ "${1-}" == --self-test ]]; then
  repo=example/project
  ref=refs/heads/main
  workflow="$repo/.github/workflows/ci.yml@$ref"
  count=0
  while read -r event result upload cancelled expected; do
    decision=no
    if can_deploy "$event" "$ref" "$workflow" "$repo" "$result" "$upload" "$cancelled"; then
      decision=yes
      count=$((count + 1))
    fi
    [[ "$decision" == "$expected" ]] || exit 1
  done <<'CASES'
workflow_dispatch success success false yes
workflow_dispatch failure success false yes
workflow_dispatch skipped skipped false no
workflow_dispatch success success true no
pull_request success success false no
CASES
  [[ "$count" -eq 2 ]]
  if can_deploy workflow_dispatch "$ref" "$repo/.github/workflows/release.yml@$ref" "$repo" success success false; then
    exit 1
  fi
  printf '%s\n' '5 coverage artifact cases passed. Two deployments allowed.'
  exit 0
fi

[[ "$#" -eq 7 ]]
can_deploy "$@"
