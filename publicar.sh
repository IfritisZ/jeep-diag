#!/bin/bash
# Publica la versión de Cargo.toml: GitHub la prueba y compila, este Mac la firma y la sube.
#   ./publicar.sh "Qué cambió" "Otra cosa que cambió"
# La llave está en el llavero de este Mac ("Jeep Diag firma"). Sin ella no se puede publicar.
set -euo pipefail
cd "$(dirname "$0")"
repo=IfritisZ/openOBD
[ $# -gt 0 ] || { echo 'Di qué cambió: ./publicar.sh "Una frase por cambio"'; exit 1; }
[ -z "$(git status --porcelain)" ] || { echo "Hay cambios sin guardar en git."; exit 1; }
git fetch -q origin
[ "$(git rev-parse HEAD)" = "$(git rev-parse origin/main)" ] || { echo "Falta subir o bajar cambios de main."; exit 1; }
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
if gh release view "v$version" -R $repo >/dev/null 2>&1; then echo "La $version ya está publicada."; exit 1; fi
if ! git ls-remote --exit-code origin "refs/tags/v$version" >/dev/null; then
  git tag "v$version" 2>/dev/null || true
  git push -q origin "v$version"
fi
commit=$(git rev-list -n1 "v$version")
[ "$commit" = "$(git rev-parse HEAD)" ] || { echo "La v$version ya apunta a otro commit. Sube el número de versión."; exit 1; }

echo "Compilando la $version en GitHub…"
run=""
for _ in $(seq 20); do
  run=$(gh run list -R $repo -w compilar.yml -b "v$version" -c "$commit" -L1 --json databaseId --jq '.[0].databaseId // empty')
  [ -n "$run" ] && break
  sleep 3
done
[ -n "$run" ] || { echo "GitHub no empezó a compilar."; exit 1; }
gh run watch "$run" -R $repo --exit-status --interval 15 >/dev/null || { echo "Falló: gh run view $run -R $repo --log-failed"; exit 1; }

carpeta=$(mktemp -d)
gh run download "$run" -R $repo -D "$carpeta/partes"
lista="$carpeta/version.txt"
{
  # El nombre viejo se queda: lo revisan las apps ya instaladas.
  echo "jeep-diag 1"
  echo "version $version"
  for nota in "$@"; do echo "nota ${nota//$'\n'/ }"; done
  for par in "macos jeep-diag-mac.tar.gz" "windows jeep-diag-windows.exe" "linux jeep-diag-linux"; do
    read -r sistema nombre <<<"$par"
    mv "$carpeta/partes/$nombre/$nombre" "$carpeta/$nombre"
    echo "archivo $sistema $nombre $(stat -f %z "$carpeta/$nombre") $(shasum -a 256 "$carpeta/$nombre" | cut -d' ' -f1)"
  done
} > "$lista"
security find-generic-password -s "Jeep Diag firma" -w | cargo run -q --locked --example firmar -- firmar "$lista"
cargo run -q --locked --example firmar -- revisar "$lista"
{ cat CREDITOS.md; echo; python3 -I licencias.py; } > "$carpeta/LICENCIAS.txt"
printf -- '- %s\n' "$@" > "$carpeta/notas.md"
gh release create "v$version" -R $repo --verify-tag --title "openOBD $version" --notes-file "$carpeta/notas.md" \
  "$carpeta"/jeep-diag-* "$lista" "$lista.firma" "$carpeta/LICENCIAS.txt"
