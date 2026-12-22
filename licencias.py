"""Junta los textos de licencia de las bibliotecas que van dentro de la app."""
import json, pathlib, subprocess

data = json.loads(subprocess.check_output(["cargo", "metadata", "--format-version", "1", "--locked"]))
seen = {}
print("Jeep Diag usa estas bibliotecas de código abierto.\n")
for p in sorted(data["packages"], key=lambda p: p["name"]):
    if p["name"] == "jeep-diag":
        continue
    print(f"{p['name']} {p['version']}: {p['license'] or 'ver su texto'}  {p['repository'] or ''}")
    folder = pathlib.Path(p["manifest_path"]).parent
    for file in sorted(folder.iterdir()):
        if file.is_file() and file.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE")):
            seen.setdefault(file.read_text(errors="replace").strip(), []).append(p["name"])
for text, names in seen.items():
    print("\n" + "=" * 78 + "\n" + ", ".join(sorted(set(names))) + "\n\n" + text)
