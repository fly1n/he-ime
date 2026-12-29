"""Generate offline shape annotations from https://flypy.cc/ix/ixdata.json."""

import argparse
import hashlib
import json
from pathlib import Path
import re
import unicodedata


def import_hints(source: Path, target: Path) -> None:
    raw = source.read_bytes()
    records = json.loads(raw.decode("utf-8-sig"))
    rows = []
    for char, record in sorted(records.items()):
        if len(char) != 1 or not unicodedata.name(char, "").startswith("CJK UNIFIED IDEOGRAPH-"):
            continue
        components = record["2"].split()
        suffixes = {
            code[-2:]
            for token in record["1"].split()
            if (code := token.strip("-+*")) and re.fullmatch(r"[a-z]{4}", code)
        }
        if len(components) < 2 or len(suffixes) != 1:
            continue
        first, last = components[0], components[-1]
        if any(unicodedata.category(c).startswith("C") for c in first + last):
            continue
        initial, final = next(iter(suffixes))
        rows.append(f"{char}\t{first}({initial})＋{last}({final})\n")

    if len(rows) < 7000:
        raise ValueError(f"Unexpectedly few shape hints: {len(rows)}")
    header = (
        "# Source: https://flypy.cc/ix/ixdata.json\n"
        f"# Source SHA-256: {hashlib.sha256(raw).hexdigest()}\n"
    )
    target.write_text(header + "".join(rows), encoding="utf-8", newline="\n")
    print(f"{len(rows)} single-character shape hints")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path, help="A local copy of ixdata.json")
    parser.add_argument("--out", type=Path, default=Path("data/shape_hints.tsv"))
    args = parser.parse_args()
    import_hints(args.source, args.out)
