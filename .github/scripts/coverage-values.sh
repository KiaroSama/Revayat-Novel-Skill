#!/usr/bin/env bash
set -euo pipefail

measure_coverage() {
  local covered=$1 total=$2 percent result=failure
  # Bound the decimal inputs before Bash arithmetic and the display rounding.
  [[ "$covered" =~ ^(0|[1-9][0-9]{0,8})$ && "$total" =~ ^[1-9][0-9]{0,8}$ ]] || return 1
  (( covered <= total )) || return 1
  percent=$(LC_ALL=C awk -v n="$covered" -v d="$total" 'BEGIN { printf "%.2f%%", n*100/d }') || return 1
  if (( 100 * covered > 85 * total )); then result=success; fi
  printf '%s %s\n' "$percent" "$result"
}

validate_coverage() {
  local measured
  measured=$(measure_coverage "$1" "$2") || return 1
  [[ "$measured" == "$3 $4" ]]
}

if [[ "${1-}" == --self-test ]]; then
  count=0
  while IFS='|' read -r covered total percent result expected; do
    decision=no
    if validate_coverage "$covered" "$total" "$percent" "$result"; then
      decision=yes
      count=$((count + 1))
    fi
    [[ "$decision" == "$expected" ]] || exit 1
  done <<'CASES'
86|100|86.00%|success|yes
85|100|85.00%|failure|yes
||88.00%|success|no
86|100|86.0%|success|no
101|100|101.00%|success|no
86|100|86.00%|cancelled|no
CASES
  [[ "$count" -eq 2 ]]
  validate_coverage 850001 1000000 85.00% success
  if validate_coverage 85 100 85.00% success; then exit 1; fi
  if validate_coverage 01 10 10.00% failure; then exit 1; fi
  if validate_coverage 1 0 100.00% success; then exit 1; fi
  printf '%s\n' '6 coverage value cases passed. Two publishable measurements.'
  exit 0
fi

if [[ "${1-}" == --validate ]]; then
  shift
  [[ "$#" -eq 4 ]]
  validate_coverage "$@"
else
  [[ "$#" -eq 2 ]]
  measure_coverage "$@"
fi
