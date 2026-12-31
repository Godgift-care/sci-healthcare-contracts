#!/usr/bin/env python3
"""Render the contract interface JSON specs as a Markdown reference.

The input is the JSON that `stellar contract info interface --output json`
writes for each `sci_<contract>.wasm`. Every function, type, error and event
in the spec is rendered, with the docs and type names the Stellar host sees.

Output is deterministic: the same specs always produce the same Markdown, so
CI can regenerate the page and fail when the committed copy drifts.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

CONTRACT_ORDER = ["registry", "voucher", "receipt", "sponsor", "faucet"]

SCALAR_NAMES = {
    "address": "Address",
    "bool": "bool",
    "bytes": "Bytes",
    "duration": "Duration",
    "i128": "i128",
    "i32": "i32",
    "i64": "i64",
    "string": "String",
    "symbol": "Symbol",
    "timepoint": "Timepoint",
    "u128": "u128",
    "u32": "u32",
    "u64": "u64",
    "val": "Val",
    "void": "()",
}

HEADER = """---
title: Contract interface reference
nav_order: 23
---

# Contract interface reference

Generated from the contract wasm interface specs, the same data
`stellar contract info interface` reads: every function signature, type,
error code and event each contract exposes. Do not edit this page by hand;
change the contracts or the renderer and run
`./scripts/generate-interface-reference.sh`.

Reference version: `{version}`.
"""


def text(doc: object) -> str:
    """Turn a spec doc string into readable Markdown text."""
    if not isinstance(doc, str):
        return ""
    # The specs carry the source line breaks as the two characters `\n`.
    value = doc.replace("\\n", "\n").strip()
    # The contract spec keeps at most SPEC_DOC_LIMIT bytes of a doc comment
    # and cuts the rest mid-word. Show where it was cut instead of printing
    # half a word.
    if spec_doc_bytes(doc) >= SPEC_DOC_LIMIT:
        value = value[: max(value.rfind(" "), value.rfind("\n"))].rstrip() + " …"
        value += "\n\n*(Truncated by the contract spec; see the source for the rest.)*"
    return value


SPEC_DOC_LIMIT = 1024


def spec_doc_bytes(doc: str) -> int:
    """Length in bytes of a doc as stored in the spec, before escaping."""
    return len(re.sub(r"\\(x[0-9a-fA-F]{2}|.)", "x", doc))


def one_line(doc: object) -> str:
    return " ".join(part.strip() for part in text(doc).splitlines() if part.strip())


def quote_block(doc: object) -> list[str]:
    body = text(doc)
    if not body:
        return []
    lines = []
    for line in body.splitlines():
        lines.append(f"> {line}".rstrip())
    return lines + [""]


def escape_cell(value: str) -> str:
    return value.replace("|", "\\|").replace("\n", "<br>")


def render_type(value: object) -> str:
    if isinstance(value, str):
        return SCALAR_NAMES.get(value, value)
    if isinstance(value, list):
        return ", ".join(render_type(item) for item in value)
    if isinstance(value, dict):
        if len(value) == 1:
            kind, inner = next(iter(value.items()))
            if kind == "udt":
                return inner.get("name", "Udt")
            if kind == "option":
                return f"Option<{render_type(inner)}>"
            if kind == "vec":
                return f"Vec<{render_type(inner.get('element_type'))}>"
            if kind == "bytes_n":
                return f"BytesN<{inner.get('n')}>"
            if kind == "tuple":
                return "(" + ", ".join(render_type(v) for v in inner.get("value_types", [])) + ")"
            if kind == "result":
                ok = render_type(inner.get("ok_type"))
                err = render_type(inner.get("error_type"))
                return f"Result<{ok}, {err}>"
            if kind == "map":
                return f"Map<{render_type(inner.get('key_type'))}, {render_type(inner.get('value_type'))}>"
        return json.dumps(value, sort_keys=True, separators=(",", ":"))
    return str(value)


def render_outputs(outputs: list) -> str:
    if not outputs:
        return "()"
    if len(outputs) == 1:
        out = outputs[0]
        if isinstance(out, dict) and set(out.keys()) == {"result"}:
            result = out["result"]
            ok = result.get("ok_type")
            err = result.get("error_type")
            if err in (None, "void"):
                return render_type(ok)
            return f"Result<{render_type(ok)}, {render_type(err)}>"
        return render_type(out)
    return "(" + ", ".join(render_type(item) for item in outputs) + ")"


def render_function(fn: dict) -> list[str]:
    name = fn["name"]
    params = ", ".join(
        f"{item['name']}: {render_type(item['type_'])}" for item in fn.get("inputs", [])
    )
    returns = render_outputs(fn.get("outputs", []))
    lines = [f"#### `{name}`", ""]
    lines.append(f"`{name}({params}) -> {returns}`")
    lines.append("")
    lines += quote_block(fn.get("doc"))
    if fn.get("inputs"):
        lines.append("| Parameter | Type | Description |")
        lines.append("| --- | --- | --- |")
        for item in fn["inputs"]:
            desc = escape_cell(one_line(item.get("doc"))) or "—"
            lines.append(
                f"| `{item['name']}` | `{escape_cell(render_type(item['type_']))}` | {desc} |"
            )
        lines.append("")
    return lines


def render_error(err: dict) -> list[str]:
    lines = [f"#### `{err['name']}`", ""]
    lines += quote_block(err.get("doc"))
    lines.append("| Code | Error | Description |")
    lines.append("| --- | --- | --- |")
    cases = sorted(err.get("cases", []), key=lambda case: (case.get("value", 0), case["name"]))
    for case in cases:
        desc = escape_cell(one_line(case.get("doc"))) or "—"
        lines.append(f"| {case.get('value')} | `{case['name']}` | {desc} |")
    lines.append("")
    return lines


def render_struct(item: dict) -> list[str]:
    lines = [f"#### `{item['name']}`", "", "Struct.", ""]
    lines += quote_block(item.get("doc"))
    lines.append("| Field | Type | Description |")
    lines.append("| --- | --- | --- |")
    for field in item.get("fields", []):
        desc = escape_cell(one_line(field.get("doc"))) or "—"
        lines.append(
            f"| `{field['name']}` | `{escape_cell(render_type(field['type_']))}` | {desc} |"
        )
    lines.append("")
    return lines


def render_enum(item: dict) -> list[str]:
    lines = [f"#### `{item['name']}`", "", "Enum.", ""]
    lines += quote_block(item.get("doc"))
    lines.append("| Case | Value | Description |")
    lines.append("| --- | --- | --- |")
    for case in item.get("cases", []):
        desc = escape_cell(one_line(case.get("doc"))) or "—"
        lines.append(f"| `{case['name']}` | {case.get('value')} | {desc} |")
    lines.append("")
    return lines


def render_union(item: dict) -> list[str]:
    lines = [f"#### `{item['name']}`", "", "Union.", ""]
    lines += quote_block(item.get("doc"))
    lines.append("| Case | Payload | Description |")
    lines.append("| --- | --- | --- |")
    for case in item.get("cases", []):
        doc = ""
        payload = "()"
        name = "?"
        for key, value in case.items():
            if key == "doc":
                doc = value
            elif key == "void_v0":
                payload = "()"
                doc = value.get("doc", doc)
                name = value.get("name", "?")
            elif key == "tuple_v0":
                payload = "(" + ", ".join(
                    render_type(t) for t in value.get("type_", [])
                ) + ")"
                doc = value.get("doc", doc)
                name = value.get("name", "?")
            elif key == "struct_v0":
                fields = ", ".join(
                    f"{f['name']}: {render_type(f['type_'])}"
                    for f in value.get("fields", [])
                )
                payload = "{" + fields + "}"
                doc = value.get("doc", doc)
                name = value.get("name", "?")
        desc = escape_cell(one_line(doc)) or "—"
        lines.append(
            f"| `{name}` | `{escape_cell(payload)}` | {desc} |"
        )
    lines.append("")
    return lines


def render_event(event: dict) -> list[str]:
    names = event.get("prefix_topics") or [event["name"]]
    event_name = names[0] if names else event["name"]
    lines = [f"#### `{event_name}`", ""]
    lines.append(f"Struct `{event['name']}`; data format `{event.get('data_format', 'map')}`.")
    lines.append("")
    lines += quote_block(event.get("doc"))
    if names:
        lines.append("Topics: " + ", ".join(f"`{topic}`" for topic in names))
        lines.append("")
    params = event.get("params", [])
    if params:
        lines.append("| Field | Location | Type | Description |")
        lines.append("| --- | --- | --- | --- |")
        for param in params:
            desc = escape_cell(one_line(param.get("doc"))) or "—"
            lines.append(
                "| `{}` | {} | `{}` | {} |".format(
                    param["name"],
                    param.get("location", "data").replace("_", " "),
                    escape_cell(render_type(param["type_"])),
                    desc,
                )
            )
        lines.append("")
    return lines


def contract_name(path: Path) -> str:
    stem = path.stem
    return stem[4:] if stem.startswith("sci_") else stem


def render_contract(name: str, entries: list) -> list[str]:
    functions = []
    structs = []
    enums = []
    unions = []
    errors = []
    events = []
    for entry in entries:
        if not isinstance(entry, dict):
            continue
        if "function_v0" in entry:
            functions.append(entry["function_v0"])
        elif "udt_struct_v0" in entry:
            structs.append(entry["udt_struct_v0"])
        elif "udt_enum_v0" in entry:
            enums.append(entry["udt_enum_v0"])
        elif "udt_union_v0" in entry:
            unions.append(entry["udt_union_v0"])
        elif "udt_error_enum_v0" in entry:
            errors.append(entry["udt_error_enum_v0"])
        elif "event_v0" in entry:
            events.append(entry["event_v0"])

    functions.sort(key=lambda item: item["name"])
    structs.sort(key=lambda item: item["name"])
    enums.sort(key=lambda item: item["name"])
    unions.sort(key=lambda item: item["name"])
    errors.sort(key=lambda item: item["name"])
    events.sort(key=lambda item: (item.get("prefix_topics") or [item["name"]])[0])

    lines = [f"## {name}", ""]
    def count(n: int, noun: str) -> str:
        return f"{n} {noun}" + ("" if n == 1 else "s")

    lines.append(
        f"{count(len(functions), 'function')}, "
        f"{count(len(errors), 'error enum')}, "
        f"{count(len(events), 'event')}, "
        f"{count(len(structs) + len(enums) + len(unions), 'custom type')}."
    )
    lines.append("")

    lines += ["### Functions", ""]
    if functions:
        for fn in functions:
            lines += render_function(fn)
    else:
        lines += ["No functions in this spec.", ""]

    lines += ["### Events", ""]
    if events:
        for event in events:
            lines += render_event(event)
    else:
        lines += ["No events in this spec.", ""]

    lines += ["### Errors", ""]
    if errors:
        for err in errors:
            lines += render_error(err)
    else:
        lines += ["No error enum in this spec.", ""]

    lines += ["### Types", ""]
    for item in structs:
        lines += render_struct(item)
    for item in enums:
        lines += render_enum(item)
    for item in unions:
        lines += render_union(item)
    if not (structs or enums or unions):
        lines += ["No custom types in this spec.", ""]

    return lines


def render(specs_dir: Path, version: str) -> str:
    specs = sorted(specs_dir.glob("sci_*.json"))
    if not specs:
        raise SystemExit(
            f"error: no sci_*.json specs in {specs_dir}. "
            "Run ./scripts/export-specs.sh first."
        )

    ordered = []
    unknown = []
    rank = {name: index for index, name in enumerate(CONTRACT_ORDER)}
    for path in specs:
        name = contract_name(path)
        entry = (rank.get(name, len(CONTRACT_ORDER)), name, path)
        if name in rank:
            ordered.append(entry)
        else:
            unknown.append(entry)
    ordered.sort(key=lambda item: (item[0], item[1]))
    unknown.sort(key=lambda item: item[1])

    lines = [HEADER.format(version=version).rstrip(), ""]
    for _, name, path in ordered + unknown:
        entries = json.loads(path.read_text(encoding="utf-8"))
        lines += render_contract(name, entries)
        lines.append("---")
        lines.append("")
    # Drop the trailing separator so the file ends with the last section.
    while lines and lines[-1] in ("", "---"):
        lines.pop()
    lines.append("")
    return "\n".join(lines)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--specs-dir", default="dist", help="directory with sci_*.json specs")
    parser.add_argument("--output", required=True, help="Markdown file to write, or - for stdout")
    parser.add_argument("--version", default="0.0.0", help="reference version shown in the header")
    parser.add_argument("--check", action="store_true", help="fail if the output file differs")
    args = parser.parse_args()

    rendered = render(Path(args.specs_dir), args.version)
    if args.output == "-":
        sys.stdout.write(rendered)
        return 0

    output = Path(args.output)
    if args.check:
        if not output.exists():
            print(f"error: {output} does not exist", file=sys.stderr)
            return 1
        if output.read_text(encoding="utf-8") != rendered:
            print(
                f"error: {output} is stale. Run ./scripts/generate-interface-reference.sh",
                file=sys.stderr,
            )
            return 1
        return 0

    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(rendered, encoding="utf-8")
    print(f"  {output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
