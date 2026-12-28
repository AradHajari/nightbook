#!/bin/sh
# Installs or updates Nightbook on macOS and Linux: downloads the program, checks it, and runs `nightbook setup`.
# curl -fsSL https://raw.githubusercontent.com/AradHajari/nightbook/main/install.sh | sh
set -eu

releases=${NIGHTBOOK_RELEASES:-https://github.com/AradHajari/nightbook/releases/latest/download}
folder=${NIGHTBOOK_FOLDER:-$HOME/.local/bin}
mkdir -p "$folder"
folder=$(cd "$folder" && pwd)

case "$(uname -s) $(uname -m)" in
  "Darwin arm64") target=aarch64-apple-darwin ;;
  "Linux x86_64") target=x86_64-unknown-linux-gnu ;;
  "Linux aarch64" | "Linux arm64") target=aarch64-unknown-linux-gnu ;;
  *)
    echo "There is no ready-made Nightbook for $(uname -s) on $(uname -m)." >&2
    exit 1
    ;;
esac

file=nightbook-$target.tar.gz
work=$(mktemp -d)
new=$folder/.nightbook-$$
trap 'rm -rf "$work" "$new"' EXIT
cd "$work"
curl -fsSL --proto '=https,file' "$releases/$file" -o "$file"
curl -fsSL --proto '=https,file' "$releases/SHA256SUMS" -o SHA256SUMS
if command -v sha256sum >/dev/null; then sum=$(sha256sum "$file"); else sum=$(shasum -a 256 "$file"); fi
if ! grep -qxF "${sum%% *}  $file" SHA256SUMS; then
  echo "$file is not what was released." >&2
  exit 1
fi

tar -xzf "$file"
if ! ./nightbook --version >/dev/null; then
  echo "Nightbook does not run here. On Linux it needs glibc 2.39: Ubuntu 24.04, Debian 13, Fedora 40, or newer." >&2
  exit 1
fi
# Agents may be running the old one, so the new one takes its place in one step, from the same disk.
mv nightbook "$new"
mv -f "$new" "$folder/nightbook"
case "$folder" in "$HOME"/*) shown="~${folder#"$HOME"}" ;; *) shown=$folder ;; esac
echo "Installed $("$folder/nightbook" --version) in $shown."
case ":$PATH:" in
  *":$folder:"*) ;;
  *) echo "To type \"nightbook\" in a terminal, add $folder to your PATH." ;;
esac

# The questions need a terminal, and standard input is this script.
if [ -t 1 ] && (: </dev/tty) 2>/dev/null; then "$folder/nightbook" setup </dev/tty; else echo "Next: $shown/nightbook setup (with --yes it connects every agent it finds, without asking)"; fi
