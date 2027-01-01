#!/bin/sh
# Installs or updates Vixi Memory on macOS and Linux: downloads the program, checks it, and runs `vixi-memory setup`.
# curl -fsSL https://raw.githubusercontent.com/AradHajari/vixi-memory/main/install.sh | sh
set -eu

releases=${VIXI_MEMORY_RELEASES:-${NIGHTBOOK_RELEASES:-https://github.com/AradHajari/vixi-memory/releases/latest/download}}
folder=${VIXI_MEMORY_FOLDER:-${NIGHTBOOK_FOLDER:-$HOME/.local/bin}}
mkdir -p "$folder"
folder=$(cd "$folder" && pwd)

case "$(uname -s) $(uname -m)" in
  "Darwin arm64") target=aarch64-apple-darwin ;;
  "Linux x86_64") target=x86_64-unknown-linux-gnu ;;
  "Linux aarch64" | "Linux arm64") target=aarch64-unknown-linux-gnu ;;
  *)
    echo "There is no ready-made Vixi Memory for $(uname -s) on $(uname -m)." >&2
    exit 1
    ;;
esac

file=vixi-memory-$target.tar.gz
work=$(mktemp -d)
new=$folder/.vixi-memory-$$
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
if ! ./vixi-memory --version >/dev/null; then
  echo "Vixi Memory does not run here. On Linux it needs glibc 2.39: Ubuntu 24.04, Debian 13, Fedora 40, or newer." >&2
  exit 1
fi
# AI apps may be running the old one, so the new one takes its place in one step, from the same disk.
mv vixi-memory "$new"
mv -f "$new" "$folder/vixi-memory"
# Until version 0.2 it was called nightbook. Chats that are open, and settings that still say so, go on with this one.
case "$("$folder/nightbook" --version 2>/dev/null)" in
  "nightbook "* | "vixi-memory "*)
    ln -s vixi-memory "$new"
    mv -f "$new" "$folder/nightbook"
    ;;
esac
case "$folder" in "$HOME"/*) shown="~${folder#"$HOME"}" ;; *) shown=$folder ;; esac
echo "Installed $("$folder/vixi-memory" --version) in $shown."
case ":$PATH:" in
  *":$folder:"*) ;;
  *)
    case "$folder" in "$HOME"/*) named="\$HOME${folder#"$HOME"}" ;; *) named=$folder ;; esac
    line="echo 'export PATH=\"$named:\$PATH\"' >>"
    shell=${SHELL:-}
    case "${shell##*/} $(uname -s)" in
      "zsh "*) line="$line ~/.zshrc" ;;
      "bash Darwin") line="$line ~/.bash_profile" ;;
      "bash "*) line="$line ~/.bashrc" ;;
      "fish "*) line="fish_add_path \"$named\"" ;;
      *) line= ;;
    esac
    if [ -n "$line" ]; then
      echo "To type \"vixi-memory\" in a terminal, run this line once, then open a new terminal:"
      echo "  $line"
    else
      echo "To type \"vixi-memory\" in a terminal, add $folder to your PATH, then open a new terminal."
    fi
    ;;
esac
first=$(command -v vixi-memory || true)
if [ -n "$first" ] && [ ! "$first" -ef "$folder/vixi-memory" ]; then
  echo "Another program called vixi-memory comes first in your PATH: $first"
  echo "Remove it, or put $folder before its folder. Until then, type $shown/vixi-memory instead."
fi

# The questions need a terminal, and standard input is this script.
if [ -t 1 ] && (: </dev/tty) 2>/dev/null; then "$folder/vixi-memory" setup </dev/tty; else echo "Next: $shown/vixi-memory setup (with --yes it connects every AI app it finds, without asking)"; fi
