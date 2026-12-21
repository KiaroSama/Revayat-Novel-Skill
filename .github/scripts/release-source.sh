#!/usr/bin/env bash
set -euo pipefail

source_allowed() {
  [[ "$1" == 'refs/heads/main' && "$2" =~ ^[0-9a-f]{40}$ ]]
}

if [[ "${1-}" == '--self-test' ]]; then
  sha=0123456789abcdef0123456789abcdef01234567
  for ref in refs/heads/main refs/tags/9.8.7 refs/tags/v9.8.7 refs/heads/side; do
    accepted=no
    if source_allowed "$ref" "$sha"; then accepted=yes; fi
    expected=no
    if [[ "$ref" == 'refs/heads/main' ]]; then expected=yes; fi
    [[ "$accepted" == "$expected" ]] || exit 1
  done
  if source_allowed 'refs/heads/main' 'invalid'; then exit 1; fi
  printf '%s\n' '4 release source cases passed.'
  exit 0
fi

if [[ "$#" -ne 2 ]] || ! source_allowed "$1" "$2"; then
  printf '%s\n' 'Dispatch the release from main at a verified source commit.' >&2
  exit 1
fi
