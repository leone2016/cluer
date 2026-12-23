#!/bin/sh
# Uso: run.sh <modelo.gguf> <mmproj.gguf> <etiqueta> [ancho ...]
# Arranca llama-server solo en local, mide y lo detiene.
set -eu
model=$1 mmproj=$2 label=$3; shift 3
here=$(dirname "$0")
llama-server -m "$model" --mmproj "$mmproj" -ngl 99 -fa on -c 16384 -np 1 \
  --host 127.0.0.1 --port 8971 >"${TMPDIR:-/tmp}/cluer-l0.log" 2>&1 &
pid=$!
trap 'kill $pid 2>/dev/null' EXIT
n=0
until curl -sf http://127.0.0.1:8971/health >/dev/null; do
  n=$((n + 1)); [ $n -lt 180 ] || { echo "el servidor no arrancó"; exit 1; }
  sleep 1
done
"${PYTHON:-python3}" "$here/bench.py" http://127.0.0.1:8971 "$label" "$@"
