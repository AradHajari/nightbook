#!/bin/bash
# Real places for examples/sharing.rs, one at a time: bench/sharing/run.sh github | icloud | s3
# Makes what it needs, named vixi-memory-test-…, and deletes it again. It touches nothing else.
set -euo pipefail
cd "$(dirname "$0")/../.."
cargo build --release --quiet --example sharing
run=target/release/examples/sharing
# TEST names an earlier one to use again, for a token that may not delete repositories.
name=${TEST:-vixi-memory-test-$(openssl rand -hex 4)}
[[ $name == vixi-memory-test-* ]] || exit 1

case ${1:-} in
github)
  repository=$(gh api user --jq .login)/$name
  gh repo view "$repository" >/dev/null 2>&1 ||
    gh repo create "$repository" --private --description "A test of Vixi Memory with made-up text. Can be deleted."
  url=https://github.com/$repository.git
  # At the end, everything of Vixi Memory's there goes. So nothing may be there now.
  if [[ -n $(git ls-remote --heads "$url" 'refs/heads/nightbook/*') ]]; then
    echo "Another test uses $repository. Wait for it, or take another one."
    exit 1
  fi
  clean() {
    git ls-remote --heads "$url" 'refs/heads/nightbook/*' | cut -f 2 | xargs git push --quiet --delete "$url"
    gh repo delete "$repository" --yes || echo "Still there, without our files: $repository. Delete it by hand."
  }
  trap clean EXIT
  "$run" git "$url"
  "$run" folder "$(mktemp -d)" git "$url" | grep "second place"
  ;;
icloud)
  folder="$HOME/Library/Mobile Documents/com~apple~CloudDocs/$name"
  mkdir "$folder"
  trap 'rm -r "$folder"' EXIT
  "$run" folder "$folder"
  ;;
s3)
  # Another S3 server than Amazon's, in a container that only this computer reaches.
  export S3_KEY=made-up-key S3_SECRET=made-up-secret
  docker run --rm --detach --name "$name" --publish 127.0.0.1:9123:7070 \
    --env ROOT_ACCESS_KEY=$S3_KEY --env ROOT_SECRET_KEY=$S3_SECRET --entrypoint sh \
    versity/versitygw:latest -c "mkdir -p /data/$name && exec versitygw posix /data" >/dev/null
  trap 'docker stop "$name" >/dev/null' EXIT
  until curl --silent --output /dev/null http://127.0.0.1:9123; do sleep 0.2; done
  "$run" s3 "http://127.0.0.1:9123/$name"
  ;;
*)
  echo "bench/sharing/run.sh github | icloud | s3"
  exit 1
  ;;
esac
