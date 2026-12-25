#!/usr/bin/env bash
# Deploys things.
set -euo pipefail

readonly VERSION="1.2"
export TARGET=prod
declare -a HOSTS=(a b)
count=0

# Prints a message.
log() {
  local message="$1"
  echo "$message"
}

function deploy {
  log "deploying ${TARGET}"
  inner() { :; }
}

if [[ -n "${DEBUG:-}" ]]; then
  debug() { log "$@"; }
fi

alias ll='ls -l'
deploy "$@"
