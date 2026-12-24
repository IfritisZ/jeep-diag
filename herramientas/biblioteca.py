#!/usr/bin/env python3
"""Arma recursos/autos.txt y recursos/codigos_marcas.txt desde tres proyectos públicos.

  python3 -I herramientas/biblioteca.py OBDB OPENDBC CODIGOS

OBDB     carpeta con un Marca-Modelo.json por auto (signalsets/v3/default.json de cada
         repositorio de github.com/OBDb, licencia CC BY-SA 4.0)
OPENDBC  carpeta con el fingerprints.py de cada marca, llamado marca.py
         (github.com/commaai/opendbc, licencia MIT)
CODIGOS  carpeta data/source-data de github.com/Wal33D/dtc-database (licencia MIT)

De OBDb se usa solo lo que ahí está confirmado (sin "dbg"), salvo en los autos que se indican más abajo, y que se puede leer sin abrir una
sesión de diagnóstico.
"""
import collections
import json
import pathlib
import re
import sys

obdb, opendbc, codes = map(pathlib.Path, sys.argv[1:4])
out = pathlib.Path(__file__).resolve().parent.parent / "recursos"

TWO_WORDS = ["Alfa-Romeo", "Aston-Martin", "Land-Rover", "Mercedes-Benz", "Rolls-Royce"]
SAME = {"SEAT": "Seat", "FIAT": "Fiat", "INFINITI": "Infiniti", "VauxhallOpel": "Opel", "smart": "Smart",
        "Mercedes-Benz": "Mercedes-Benz"}


def brand_and_model(name):
    brand = next((b for b in TWO_WORDS if name == b or name.startswith(b + "-")), name.split("-")[0])
    model = name[len(brand):].strip("-").replace("-", " ")
    return SAME.get(brand, brand).replace("-", " ") if brand != "Mercedes-Benz" else brand, model


def address(c):
    """(tx, rx, ext) en hexadecimal, o None si la app no sabe preguntar ahí."""
    if any(k in c for k in ("din", "tst", "baud", "init")) or c.get("proto", "15765-4-11bit") != "15765-4-11bit":
        return None
    header, reply, ext = c["hdr"].upper(), c.get("rax", "").upper(), c.get("eax", "").upper()
    if len(header) == 3:
        if "pri" in c:
            return None
        reply = reply or (f"6{ext}" if header == "6F1" and ext else f"{int(header, 16) + 8:03X}")
        return (header, reply, ext) if len(reply) == 3 else None
    # 29 bits: solo la forma de la norma, 18DAxxF1.
    unit = header[2:]
    if not header.startswith("DA") or ext or c.get("pri", "18") != "18" or reply not in ("", unit, "DAF1" + unit):
        return None
    return (f"18DA{unit}F1", f"18DAF1{unit}", "")


def years(rule):
    if not rule:
        return ""
    if "years" in rule:
        return ":" + "+".join(map(str, sorted(rule["years"])))
    return f":{rule.get('from', '')}-{rule.get('to', '')}"


def number(value):
    return "" if value is None else f"{value:g}" if abs(value) < 1e5 else str(value)


def clean(text):
    return re.sub(r"[;|=\s]+", " ", str(text)).strip()


def signal(s):
    f = s["fmt"]
    flags = ("s" if f.get("sign") else "") + ("l" if f.get("blsb") else "")
    options = "|".join(f"{k}={clean(v.get('description') or v.get('value'))}" for k, v in f.get("map", {}).items())
    fields = [s.get("suggestedMetric", ""), clean(s["name"]), f.get("bix", 0), f["len"], flags,
              *(number(f.get(k)) for k in ("mul", "div", "add", "min", "max", "nullmin", "nullmax")),
              f.get("unit", ""), options]
    return ";".join(map(str, fields))


pool, cars = {}, {}
brand_modules = collections.defaultdict(lambda: collections.defaultdict(collections.Counter))
for path in sorted(obdb.glob("*.json")):
    brand, model = brand_and_model(path.stem)
    data = json.loads(path.read_text())
    kinds = {(e["hdr"], e.get("eax", "")): e["type"] for e in data.get("ecu", [])}
    used, modules = [], {}
    for c in data.get("commands", []):
        (service, ident), = c["cmd"].items()
        where = None if c.get("dbg") or service not in ("21", "22") or not c["signals"] else address(c)
        if where is None:
            continue
        kind = kinds.get((c["hdr"], c.get("eax", "")), "")
        modules[where] = modules.get(where) or kind
        text = ">" + ",".join((*where, service + ident.upper())) + "\n" + "\n".join(map(signal, c["signals"]))
        used.append((pool.setdefault(text, len(pool)), years(c.get("filter"))))
    if not used or not model:
        continue
    cars[brand, model] = sorted(set(used))
    for where, kind in modules.items():
        brand_modules[brand][where][kind] += 1

# De estos se prueban también las consultas que OBDb tiene sin confirmar: el nombre del dato lo dice, y va sin
# el tipo de dato para que no se use de odómetro ni en vivo. Frenos y dirección quedan fuera: hay reportes de
# que preguntarles datos que no conocen les deja un código guardado.
for name in ["Hyundai-Accent"]:
    extra = []
    for c in json.loads((obdb / f"{name}.json").read_text())["commands"]:
        (service, ident), = c["cmd"].items()
        where = address(c)
        if not c.get("dbg") or where is None or where[0] in ("7D1", "7D4"):
            continue
        signals = [signal({**s, "name": s["name"] + " (sin confirmar)", "suggestedMetric": ""}) for s in c["signals"]]
        text = ">" + ",".join((*where, service + ident.upper())) + "\n" + "\n".join(signals)
        extra.append((pool.setdefault(text, len(pool)), years(c.get("filter"))))
    cars[brand_and_model(name)] += extra

# Las direcciones que opendbc vio contestar en autos reales de estas marcas.
OPENDBC = {"chrysler": ["Chrysler", "Dodge", "Jeep", "Ram"], "ford": ["Ford", "Lincoln"], "honda": ["Honda", "Acura"],
           "hyundai": ["Hyundai", "Kia", "Genesis"], "mazda": ["Mazda"], "nissan": ["Nissan", "Infiniti"],
           "subaru": ["Subaru"], "toyota": ["Toyota", "Lexus"], "volkswagen": ["Volkswagen", "Audi", "Seat", "Skoda", "Cupra"]}
OFFSET = {"chrysler": -0x280, "nissan": 0x20, "volkswagen": 0x6A}
KIND = {"fwdRadar": "radar", "fwdCamera": "camera", "eps": "steering", "abs": "abs", "vsa": "abs", "srs": "airbag",
        "gateway": "gateway", "combinationMeter": "cluster", "shiftByWire": "shifter", "electricBrakeBooster": "booster",
        "hud": "hud", "dsu": "driverAssistance", "engine": "engine", "transmission": "transmission"}
for name, brands in OPENDBC.items():
    text = (opendbc / f"{name}.py").read_text()
    for (ecu, tx, sub), count in collections.Counter(re.findall(r"\(Ecu\.(\w+), 0x([0-9a-f]+), (\w+)\)", text)).items():
        tx = int(tx, 16)
        ext = "" if sub == "None" else f"{int(sub, 16):02X}"
        if tx > 0x7FF:
            where = (f"{tx:08X}", f"18DAF1{tx >> 8 & 0xFF:02X}", "")
        else:
            offset = 8 if tx >= 0x7E0 or ext else OFFSET.get(name, 8)
            where = (f"{tx:03X}", f"{tx + offset:03X}", ext)
        for brand in brands:
            brand_modules[brand][where][KIND.get(ecu, "")] += count

lines = [
    "# Autos: qué datos entrega cada uno y cómo se traducen. Lo arma herramientas/biblioteca.py; no se edita a mano.",
    "# Obra derivada de OBDb (https://github.com/OBDb), licencia CC BY-SA 4.0: este archivo tiene esa misma licencia.",
    "# Direcciones de computadores, además, de opendbc (https://github.com/commaai/opendbc), licencia MIT.",
]
lines += pool
for brand, modules in sorted(brand_modules.items()):
    lines.append(f"*{brand}")
    for where, kinds in sorted(modules.items()):
        known = [(n, k) for k, n in kinds.items() if k]
        lines.append("@" + ",".join((*where, max(known)[1] if known else "")))
    for (b, model), used in sorted(cars.items()):
        if b == brand:
            lines.append(f"-{model}")
            lines.append("=" + ",".join(f"{i}{y}" for i, y in used))
(out / "autos.txt").write_text("\n".join(lines) + "\n")

# Códigos: los de la norma, y aparte los de cada marca.
FILES = {"mazda": "Mazda", "ford": "Ford,Lincoln", "gm": "Chevrolet,GMC,Buick,Cadillac,Holden", "toyota": "Toyota,Scion",
         "lexus": "Lexus", "honda": "Honda", "acura": "Acura", "nissan": "Nissan", "infiniti": "Infiniti",
         "volkswagen": "Volkswagen,Audi,Seat,Skoda,Cupra", "bmw": "BMW,MINI", "subaru": "Subaru", "kia": "Kia,Hyundai",
         "suzuki": "Suzuki", "mitsubishi": "Mitsubishi", "mercedes": "Mercedes-Benz,Smart", "jaguar": "Jaguar",
         "chrysler": "Chrysler,Jeep,Dodge,Ram"}
lines = ["# Códigos de falla en inglés, de https://github.com/Wal33D/dtc-database, Copyright (c) 2024 Wal33D (Waleed Judah),",
         "# licencia MIT. Lo arma herramientas/biblioteca.py. Primero los de la norma; después, los de cada marca."]


def read(name, wanted):
    found = {}
    for line in (codes / f"{name}_codes.txt").read_text().splitlines():
        code, dash, text = line.partition(" - ")
        if dash and re.fullmatch(wanted, code.strip()) and len(clean(text)) > 3:
            found.setdefault(code.strip(), clean(text))
    return [f"{c};{t}" for c, t in sorted(found.items())]


spanish = {l.split(";")[0] for l in (out / "codigos.txt").read_text().splitlines()}
OWN = r"(P[13]|[BCU][123])[0-9A-F]{3}"
for name in "pbcu":
    lines += [l for l in read(name, r"(P[02]|P3[4-9]|[BCU]0)[0-9A-F]{2,3}") if l.split(";")[0] not in spanish]
for name, brands in FILES.items():
    lines += [f"*{brands}", *read(name, OWN)]
(out / "codigos_marcas.txt").write_text("\n".join(lines) + "\n")
print(f"{len(cars)} modelos de {len(brand_modules)} marcas, {len(pool)} preguntas distintas")
