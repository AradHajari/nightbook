#!/bin/sh
# Writes the licences of everything inside the program to standard output. Needs cargo-about and `npm ci --prefix web`.
set -eu
cd "$(dirname "$0")/.."

echo "Nightbook contains the software below, each part under its own licence."

part() {
  printf '\n%s\n%s\n%s\n\n' "$rule" "$1" "$rule"
}
rule=================================================================================

for package in @fontsource-variable/inter @fontsource-variable/inter-tight react react-dom scheduler; do
  part "$package"
  cat "web/node_modules/$package/LICENSE"
done

# The version that the crate `ort` builds in.
onnx=v1.31.0
for file in LICENSE ThirdPartyNotices.txt; do
  part "ONNX Runtime $onnx, $file"
  curl -fsSL --retry 5 --retry-all-errors "https://raw.githubusercontent.com/microsoft/onnxruntime/$onnx/$file"
done

cargo about generate --config packaging/about.toml packaging/licenses.hbs
