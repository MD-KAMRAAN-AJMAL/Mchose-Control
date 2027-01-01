#!/usr/bin/env python3
"""Generate src/model_data.rs from assets/models.json and the G75 Pro snapshot.

The schema data originates from MchoseHub's models.json (BY/wired 0x06/0x09
protocol family). We derive per-model performance byte offsets, key-layer wire
sizes, lighting tables and board layouts here so runtime code has no hardcoded
G75 Pro constants.

Run from the repository root:
    python3 scripts/generate_models.py
"""

import json
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MODELS_JSON = ROOT / "assets" / "models.json"
SIGNATURES_JSON = ROOT / "assets" / "wireless_signatures.json"
LAYOUT_RS = ROOT / "src" / "ui" / "keyboard_layout.rs"
OUT_RS = ROOT / "src" / "model_data.rs"

GROUP_B = {"G98_Pro", "G98_V2", "G87_V2", "UT98", "Z75", "Z75S"}
MAC_SWITCH_TWO = {"G87", "G98", "X75", "G75_Pro", "G75_V2", "KX75", "GX87", "GX87_V2"}
VERIFIED = {"G75_Pro"}
ROW_STARTS = {"backquote", "Tab", "Caps", "Left_Shift", "Left_Ctrl"}


def normalize_perf(fields):
    fields = [dict(f) for f in fields]
    for i in range(len(fields) - 1):
        a, b = fields[i], fields[i + 1]
        if (
            a["k"] == "b4"
            and b["k"] == "b4"
            and a["n"].startswith("multiColor")
            and b["n"].startswith("speed")
        ):
            fields[i], fields[i + 1] = fields[i + 1], fields[i]
    return fields


def walk_perf(fields):
    """Return (total_bytes_from_schema_start, named_offsets, effect_slots).

    The schema starts at response offset 2; the data block starts at response
    offset 8, so block offset = schema offset - 6.
    """
    off = 0
    pending_offset = None
    named = {}
    slots = {}
    for f in fields:
        name = f["n"]
        kind = f["k"]
        if kind == "arr":
            length = f.get("len", 0)
            if not name.startswith("space"):
                named[name] = off - 6
            off += length
        elif kind == "u8":
            if not name.startswith("space"):
                named[name] = off - 6
            if name.startswith("brightness"):
                mode = int(name[len("brightness") :])
                slots.setdefault(mode, {})["brightness"] = off - 6
            off += 1
        elif kind == "b4":
            if pending_offset is None:
                pending_offset = off - 6
                off += 1
            else:
                pair = pending_offset
                pending_offset = None
                if name.startswith("speed"):
                    mode = int(name[len("speed") :])
                    slots.setdefault(mode, {})["pair"] = pair
                elif name.startswith("multiColor"):
                    mode = int(name[len("multiColor") :])
                    slots.setdefault(mode, {})["pair"] = pair
        else:
            raise SystemExit(f"unexpected perf field kind {kind} for {name}")
    return off, named, slots


def walk_arrays(fields):
    """Walk simple space0 + arr fields (lighting color / DIY light)."""
    off = 0
    named = {}
    for f in fields:
        name = f["n"]
        kind = f["k"]
        if kind == "arr":
            length = f.get("len", 0)
            if not name.startswith("space") and name != "space0":
                named[name] = off - 6
            off += length
        elif kind == "u8":
            if not name.startswith("space"):
                named[name] = off - 6
            off += 1
        else:
            raise SystemExit(f"unexpected array field kind {kind} for {name}")
    return off, named


def parse_g75_labels():
    """Preserve the hand-tuned G75 Pro labels and modifier flags."""
    src = LAYOUT_RS.read_text()
    start = src.index("pub(crate) const G75_PRO_KEYS")
    end = src.index("];", start)
    block = src[start:end]
    entries = re.findall(r"PhysicalKey \{(.*?)\n    \}", block, re.S)
    labels = []
    modifiers = []
    for entry in entries:
        label = re.search(r'label: "((?:[^"\\]|\\.)*)"', entry).group(1)
        # Unescape the Rust string literal.
        label = label.replace('\\"', '"').replace("\\\\", "\\")
        is_mod = re.search(r"is_modifier: (true|false)", entry).group(1) == "true"
        labels.append(label)
        modifiers.append(is_mod)
    return labels, modifiers


def rust_str(value):
    out = ['"']
    for ch in value:
        if ch == "\\":
            out.append("\\\\")
        elif ch == '"':
            out.append('\\"')
        elif ch == "\n":
            out.append("\\n")
        elif ch == "\t":
            out.append("\\t")
        elif ch == "\r":
            out.append("\\r")
        elif ord(ch) < 0x20 or ord(ch) > 0x7E:
            out.append("\\u{%x}" % ord(ch))
        else:
            out.append(ch)
    out.append('"')
    return "".join(out)


def rust_bytes(data):
    if not data:
        return "&[]"
    return "&[" + ", ".join(str(b) for b in data) + "]"


def rust_display_name(model_id):
    return model_id.replace("_", " ")


def build_model_data():
    """Derive and validate the shared per-model protocol data once.

    Both the Rust and TypeScript generators consume this structure so they
    validate the same schema invariants and cannot drift from each other.
    """
    data = json.loads(MODELS_JSON.read_text())
    signatures = {v: k for k, v in json.loads(SIGNATURES_JSON.read_text()).items()}
    g75_labels, g75_mods = parse_g75_labels()

    entries = []
    for model_id, schema in data["models"].items():
        layout_schema = data["layouts"][model_id]
        board = layout_schema["board"]
        key_names = [field["n"] for field in schema["keyList"]]
        key_records = len(key_names)

        perf_total, perf, slots = walk_perf(normalize_perf(schema["getPerformance"]))
        if perf_total - 6 != 128:
            raise SystemExit(f"{model_id}: unexpected performance block {perf_total - 6}")
        if not slots:
            raise SystemExit(f"{model_id}: no effect slots")

        light_total, light_named = walk_arrays(schema["getLightColor"])
        light_len = light_total - 6
        color_slots = []
        for name, offset in sorted(light_named.items(), key=lambda item: item[1]):
            match = re.fullmatch(r"lightModeColor(\d+)", name)
            if match:
                mode = int(match.group(1))
                if offset + 3 <= light_len:
                    color_slots.append((mode, offset))

        diy_total, _ = walk_arrays(schema["getDiyLight"])
        rgb_len = diy_total - 6
        led_count = schema["getDiyLight"][1]["len"]
        if rgb_len != led_count * 3:
            raise SystemExit(f"{model_id}: RGB layout mismatch ({rgb_len} != {led_count} * 3)")

        effect_slots = sorted(
            (mode, item["brightness"], item["pair"])
            for mode, item in slots.items()
            if "brightness" in item and "pair" in item
        )
        # Every effect pair byte must immediately follow its brightness byte.
        for mode, brightness, pair in effect_slots:
            if pair != brightness + 1:
                raise SystemExit(f"{model_id}: mode {mode} pair {pair} != brightness {brightness}+1")

        # The setKeySetting wire layout is: command (1) + space0 (6) +
        # one 4-byte field per keyList entry (including reserved space/noChange
        # slots) + any non-keyList tail fields (usually space15, but G87 uses
        # space12) + fix (2). The header (command + space0) is supplied by the
        # transport layer; key_space15 holds the tail bytes before fix.
        key_common = layout_schema["keyWriteCommon"]
        set_fields = [
            field["n"]
            for field in schema["setKeySetting"]
            if field["n"] not in ("command", "space0", "fix")
        ]
        if set_fields[:key_records] != key_names:
            raise SystemExit(f"{model_id}: setKeySetting key fields do not match keyList order")
        tail_fields = set_fields[key_records:]
        key_space15 = []
        for name in tail_fields:
            bytes_for_field = key_common.get(name)
            if bytes_for_field is None:
                raise SystemExit(f"{model_id}: missing tail field {name} in keyWriteCommon")
            key_space15.extend(bytes_for_field)
        key_table_len = key_records * 4
        key_wire_len = key_table_len + len(key_space15) + 2
        if 7 + key_wire_len > 519:
            raise SystemExit(f"{model_id}: key layer exceeds 519-byte wired payload")

        sig = signatures.get(model_id)
        if sig is None:
            raise SystemExit(f"{model_id}: missing wireless signature")
        sig_hex = sig.lower()
        sig_bytes = [int(sig_hex[i : i + 2], 16) for i in range(0, 12, 2)]
        if len(sig_bytes) != 6:
            raise SystemExit(f"{model_id}: bad signature {sig}")

        # Build layout entries.
        rows = 0
        prev_right = 0
        row_first = True
        layout = []
        for index, key in enumerate(board):
            name = key["key"]
            if name not in key_names:
                # Non-remappable knobs on G75 V2 are not part of the key table.
                continue
            if index > 0 and name in ROW_STARTS:
                rows += 1
                prev_right = 0
                row_first = True
            slot = key_names.index(name)
            if model_id == "G75_Pro" and len(layout) < len(g75_labels):
                label = g75_labels[len(layout)]
                is_modifier = g75_mods[len(layout)]
            else:
                label = key["name"]
                first = label[:1]
                rest = label[1:]
                is_fn_key = first == "F" and rest.isdigit()
                is_modifier = label not in ("Fn",) and (
                    len(label) > 1 and not is_fn_key
                ) or label in ("↑", "↓", "←", "→")
            margin_left = 0 if row_first else key["left"] + prev_right
            layout.append(
                {
                    "slot": slot,
                    "row": rows,
                    "label": label,
                    "width": key["width"],
                    "margin_left": margin_left,
                    "is_modifier": is_modifier,
                    "default_code": key["def"],
                    "default_fn_code": key["fn"],
                }
            )
            prev_right = key.get("right", 0)
            row_first = False

        if rows != 5:
            raise SystemExit(f"{model_id}: expected 6 rows, got {rows + 1}")
        if len(set(key["slot"] for key in layout)) != len(layout):
            raise SystemExit(f"{model_id}: duplicate slots in layout")
        for key in layout:
            for code_key in ("default_code", "default_fn_code"):
                if len(key[code_key]) != 4:
                    raise SystemExit(f"{model_id}: bad code length")

        entries.append(
            {
                "id": model_id,
                "display_name": rust_display_name(model_id),
                "verified": model_id in VERIFIED,
                "signature_hex": sig_hex,
                "signature_bytes": sig_bytes,
                "report_id": 9 if model_id in GROUP_B else 6,
                "custom_light_mode": 19 if model_id in GROUP_B else 21,
                "mac_switch_on": 2 if model_id in MAC_SWITCH_TWO else 1,
                "supports_latency_one": model_id == "Z75",
                "uses_discrete_brightness": model_id == "G75_Pro",
                "key_records": key_records,
                "key_table_len": key_table_len,
                "key_space15": key_space15,
                "key_space15_len": len(key_space15),
                "key_wire_len": key_wire_len,
                "perf_len": 128,
                "perf": perf,
                "light_len": light_len,
                "rgb_len": rgb_len,
                "led_count": led_count,
                "effect_slots": [
                    {"mode": mode, "brightness": brightness, "pair": pair}
                    for mode, brightness, pair in effect_slots
                ],
                "color_slots": [
                    {"mode": mode, "offset": offset} for mode, offset in color_slots
                ],
                "layout": layout,
            }
        )
    meta = {
        "schemaSource": data.get("source"),
        "schemaSha256": data.get("sha256"),
        "schemaFetched": data.get("fetched"),
    }
    return entries, meta


def generate():
    entries, _meta = build_model_data()

    models_src = []
    prelude_src = []
    for entry in entries:
        model_id = entry["id"]
        perf = entry["perf"]
        layout_ident = "LAYOUT_" + model_id.upper()

        def codes(code):
            return "[" + ", ".join(str(x) for x in code) + "]"

        entries_src = []
        for key in entry["layout"]:
            entries_src.append(
                "    PhysicalKey {\n"
                f"        slot: {key['slot']},\n"
                f"        row: {key['row']},\n"
                f"        label: {rust_str(key['label'])},\n"
                f"        width: {key['width']:.0f}.,\n"
                f"        margin_left: {key['margin_left']:.0f}.,\n"
                f"        is_modifier: {'true' if key['is_modifier'] else 'false'},\n"
                f"        default_code: {codes(key['default_code'])},\n"
                f"        default_fn_code: {codes(key['default_fn_code'])},\n"
                "    },"
            )

        effect_src = ", ".join(
            f"EffectSlot {{ mode: {slot['mode']}, brightness: {slot['brightness']} }}"
            for slot in entry["effect_slots"]
        )
        color_src = ", ".join(
            f"ColorSlot {{ mode: {slot['mode']}, offset: {slot['offset']} }}"
            for slot in entry["color_slots"]
        )
        sig_bytes = entry["signature_bytes"]
        sig_src = (
            "Some(["
            + ", ".join(str(b) for b in sig_bytes)
            + "])"
            if sig_bytes
            else "None"
        )
        mode_offset = perf.get("mode")

        prelude_src.append(
            f"""pub(crate) static {layout_ident}: &[PhysicalKey] = &[
{chr(10).join(entries_src)}
];

static EFFECTS_{model_id.upper()}: &[EffectSlot] = &[{effect_src}];
static COLORS_{model_id.upper()}: &[ColorSlot] = &[{color_src}];
"""
        )
        models_src.append(
            f"""ModelSpec {{
    id: {rust_str(model_id)},
    display_name: {rust_str(entry['display_name'])},
    wireless_signature: {sig_src},
    verified: {'true' if entry['verified'] else 'false'},
    report_id: {entry['report_id']},
    custom_light_mode: {entry['custom_light_mode']},
    mac_switch_on: {entry['mac_switch_on']},
    supports_latency_one: {'true' if entry['supports_latency_one'] else 'false'},
    key_records: {entry['key_records']},
    key_table_len: {entry['key_table_len']},
    key_space15_len: {entry['key_space15_len']},
    key_wire_len: {entry['key_wire_len']},
    key_space15: {rust_bytes(entry['key_space15'])},
    perf_len: {entry['perf_len']},
    perf_fix: [0x5a, 0xa5],
    perf_polling: {f"Some({perf['rateVal']})" if 'rateVal' in perf else 'None'},
    perf_latency: {perf['latencySwitch']},
    perf_light_type: {perf['lightType']},
    perf_light_mode: {perf['lightMode']},
    perf_win_lock: {perf['winKeySwitch']},
    perf_sleep: {perf['sleepTimeVal']},
    perf_mac_switch: {perf['macSwitch']},
    perf_mode: {f"Some({mode_offset})" if mode_offset is not None else 'None'},
    light_len: {entry['light_len']},
    rgb_len: {entry['rgb_len']},
    led_count: {entry['led_count']},
    effect_slots: EFFECTS_{model_id.upper()},
    color_slots: COLORS_{model_id.upper()},
    layout: {layout_ident},
}}"""
        )

    header = """//! Generated by `scripts/generate_models.py` from `assets/models.json`.
//! Do not edit by hand; re-run the generator after updating the schema data.

use crate::model::{
    ColorSlot, EffectSlot, ModelSpec, PhysicalKey,
};

"""
    body = "\n".join(prelude_src) + "\n"
    body += "pub(crate) static MODELS: &[ModelSpec] = &[\n"
    body += ",\n".join(models_src)
    body += ",\n];\n"
    OUT_RS.write_text(header + body)
    print(f"wrote {OUT_RS} with {len(models_src)} models")


if __name__ == "__main__":
    generate()
