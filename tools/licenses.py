"""Collects the licence texts of the libraries that ship inside the app."""
import json, pathlib, subprocess

data = json.loads(subprocess.check_output(["cargo", "metadata", "--format-version", "1", "--locked"]))
seen = {}
print("openOBD uses these open source libraries.\n")
for p in sorted(data["packages"], key=lambda p: p["name"]):
    if p["name"] == "openobd":
        continue
    print(f"{p['name']} {p['version']}: {p['license'] or 'see its text'}  {p['repository'] or ''}")
    folder = pathlib.Path(p["manifest_path"]).parent
    for file in sorted(folder.iterdir()):
        if file.is_file() and file.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE")):
            seen.setdefault(file.read_text(errors="replace").strip(), []).append(p["name"])
for text, names in seen.items():
    print("\n" + "=" * 78 + "\n" + ", ".join(sorted(set(names))) + "\n\n" + text)
