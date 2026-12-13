#!/usr/bin/env python3
"""Génère crates/zos-acs/src/registry.rs et acs/REGISTRY.md à partir de acs/registry.tsv.

Usage : python3 acs/gen_registry.py [--new-ids NOM:TYPE ...]
Les identifiants existants ne sont jamais modifiés. Un identifiant nouveau est tiré au hasard
(8 caractères A-Z0-9) et vérifié contre tous les identifiants déjà présents, y compris ceux retirés.
"""
import pathlib, re, secrets, string, sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
TSV = ROOT / "acs" / "registry.tsv"
RUST = ROOT / "crates" / "zos-acs" / "src" / "registry.rs"
DOC = ROOT / "acs" / "REGISTRY.md"
VERSION = 10
ALPHA = string.ascii_uppercase + string.digits


def read_entries():
    rows = []
    for line in TSV.read_text(encoding="utf-8").splitlines():
        if not line or line.startswith("#"):
            continue
        typ, name, ident, level, desc = line.split("\t")
        rows.append(dict(type=typ, name=name, id=ident, level=level, desc=desc))
    return rows


def new_id(used):
    while True:
        s = "".join(secrets.choice(ALPHA) for _ in range(8))
        if s not in used and not s.isdigit() and s[0].isalpha():
            return s


def check(rows):
    ids = [r["id"] for r in rows]
    names = [r["name"] for r in rows]
    assert len(set(ids)) == len(ids), "identifiant dupliqué"
    assert len(set(names)) == len(names), "nom dupliqué"
    for r in rows:
        assert re.fullmatch(r"[A-Z0-9]{8}", r["id"]), f"format invalide : {r['name']}"


def emit_rust(rows):
    out = []
    out.append("//! Registre ACS. GÉNÉRÉ par acs/gen_registry.py à partir de acs/registry.tsv : ne pas éditer à la main.")
    out.append("//! Un identifiant a une signification fixe ; un identifiant retiré ne doit jamais être réutilisé.\n")
    for typ, title in [("OP", "Opérations"), ("FIELD", "Champs"), ("CODE", "Codes")]:
        out.append(f"// {title}")
        for r in rows:
            if r["type"] == typ:
                out.append(f'pub const {r["name"]}: &str = "{r["id"]}";')
        out.append("")
    out.append(f"/// Version du registre. Incrémentée à chaque ajout d'identifiant ; documentée dans acs/REGISTRY.md.")
    out.append(f"pub const REGISTRY_VERSION: u32 = {VERSION};\n")
    out.append("/// Tous les identifiants, pour les tests de format et d'unicité.")
    out.append("pub const ALL: &[(&str, &str)] = &[")
    for r in rows:
        out.append(f'    ("{r["name"]}", {r["name"]}),')
    out.append("];\n")
    out.append("#[cfg(test)]")
    out.append("mod tests {")
    out.append("    use super::*;")
    out.append("    use std::collections::HashSet;\n")
    out.append("    #[test]")
    out.append("    fn identifiants_valides_et_uniques() {")
    out.append("        let mut seen = HashSet::new();")
    out.append("        for (name, id) in ALL {")
    out.append("            assert!(zos_core::is_valid_acs_id(id), \"format invalide : {name}\");")
    out.append("            assert!(seen.insert(*id), \"doublon : {name}\");")
    out.append("        }")
    out.append("    }\n")
    out.append("    #[test]")
    out.append(f"    fn nombre_d_identifiants() {{\n        assert_eq!(ALL.len(), {len(rows)});\n    }}")
    out.append("}")
    return "\n".join(out) + "\n"


def emit_doc(rows):
    out = [f"# Registre ACS — Version {VERSION}\n",
           "Source unique : `acs/registry.tsv`. Ce document et `crates/zos-acs/src/registry.rs` sont générés par "
           "`acs/gen_registry.py`. Règles : 8 caractères A-Z et 0-9, signification fixe, jamais réutilisés après retrait.\n"]
    titles = {"OP": ("Opérations", "| Nom | Identifiant | Niveau | Description |\n|---|---|---|---|"),
              "FIELD": ("Champs", "| Nom | Identifiant | Description |\n|---|---|---|"),
              "CODE": ("Codes de réponse", "| Nom | Identifiant | Description |\n|---|---|---|")}
    for typ in ["OP", "FIELD", "CODE"]:
        title, head = titles[typ]
        out.append(f"## {title}\n")
        out.append(head)
        for r in rows:
            if r["type"] != typ:
                continue
            if typ == "OP":
                out.append(f"| {r['name']} | {r['id']} | {r['level']} | {r['desc']} |")
            else:
                out.append(f"| {r['name']} | {r['id']} | {r['desc']} |")
        out.append("")
    out.append("Identifiants retirés : aucun à ce jour.")
    return "\n".join(out) + "\n"


def main():
    rows = read_entries()
    if "--new-ids" in sys.argv:
        pairs = sys.argv[sys.argv.index("--new-ids") + 1:]
        used = {r["id"] for r in rows}
        for p in pairs:
            name, desc_and_typ = p.split("=", 1)
            typ, level, desc = desc_and_typ.split("|", 2)
            ident = new_id(used)
            used.add(ident)
            rows.append(dict(type=typ, name=name, id=ident, level=level, desc=desc))
            print(f"{name} {ident}")
        with TSV.open("a", encoding="utf-8") as f:
            for r in rows[-len(pairs):]:
                f.write(f"{r['type']}\t{r['name']}\t{r['id']}\t{r['level']}\t{r['desc']}\n")
    check(rows)
    RUST.write_text(emit_rust(rows), encoding="utf-8")
    DOC.write_text(emit_doc(rows), encoding="utf-8")
    print(f"registre : {len(rows)} identifiants, version {VERSION}")


if __name__ == "__main__":
    main()
