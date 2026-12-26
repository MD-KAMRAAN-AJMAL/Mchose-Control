#!/usr/bin/env python3
"""Generate the browser registry from the Rust app's vendored schema data.

Usage (from the repository root or from `site/`):
    python3 site/scripts/generate-web-data.py

The output is `site/src/data/models.generated.ts`. It mirrors the per-model
values in `src/model_data.rs` by reusing the helper functions in
`scripts/generate_models.py`, so the web probes use the same report IDs,
lengths, performance offsets and effect/color slots as the desktop app.
"""

from __future__ import annotations

import json
import re
import sys
from pathlib import Path

SITE_ROOT = Path(__file__).resolve().parent.parent
REPO_ROOT = SITE_ROOT.parent
sys.path.insert(0, str(REPO_ROOT / "scripts"))

import generate_models as gm  # noqa: E402

OUT_TS = SITE_ROOT / "src" / "data" / "models.generated.ts"
GROUP_B = {"G98_Pro", "G98_V2", "G87_V2", "UT98", "Z75", "Z75S"}
MAC_SWITCH_TWO = {"G87", "G98", "X75", "G75_Pro", "G75_V2", "KX75", "GX87", "GX87_V2"}
VERIFIED = {"G75_Pro"}


def js(value: object) -> str:
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"))


def build_models() -> tuple[list[dict], dict]:
    data = json.loads(gm.MODELS_JSON.read_text())
    signatures = {v: k for k, v in json.loads(gm.SIGNATURES_JSON.read_text()).items()}
    g75_labels, g75_mods = gm.parse_g75_labels()
    models: list[dict] = []
    for model_id, schema in data["models"].items():
        layout = data["layouts"][model_id]
        key_records = len(schema["keyList"])
        signature = signatures.get(model_id)
        if signature is None:
            raise SystemExit(f"{model_id}: missing wireless signature")
        signature_hex = signature.lower()
        signature_bytes = [int(signature_hex[i : i + 2], 16) for i in range(0, 12, 2)]
        if len(signature_bytes) != 6:
            raise SystemExit(f"{model_id}: invalid signature {signature}")

        perf_total, perf, slots = gm.walk_perf(gm.normalize_perf(schema["getPerformance"]))
        if perf_total - 6 != 128:
            raise SystemExit(f"{model_id}: unexpected performance block {perf_total - 6}")
        effect_slots = []
        for mode, slot in sorted(slots.items()):
            if "brightness" not in slot or "pair" not in slot:
                continue
            if slot["pair"] != slot["brightness"] + 1:
                raise SystemExit(f"{model_id}: effect {mode} pair is not brightness + 1")
            effect_slots.append({"mode": mode, "brightness": slot["brightness"]})

        light_total, light_named = gm.walk_arrays(schema["getLightColor"])
        light_len = light_total - 6
        color_slots = []
        for name, offset in sorted(light_named.items(), key=lambda item: item[1]):
            match = re.fullmatch(r"lightModeColor(\d+)", name)
            if match and offset + 3 <= light_len:
                color_slots.append({"mode": int(match.group(1)), "offset": offset})

        diy_total, _ = gm.walk_arrays(schema["getDiyLight"])
        rgb_len = diy_total - 6
        led_count = schema["getDiyLight"][1]["len"]
        if rgb_len != led_count * 3:
            raise SystemExit(f"{model_id}: RGB layout mismatch ({rgb_len} != {led_count} * 3)")

        key_common = layout["keyWriteCommon"]
        set_fields = [
            field["n"]
            for field in schema["setKeySetting"]
            if field["n"] not in ("command", "space0", "fix")
        ]
        if set_fields[:key_records] != [field["n"] for field in schema["keyList"]]:
            raise SystemExit(f"{model_id}: setKeySetting key order does not match keyList")
        tail_fields = set_fields[key_records:]
        key_space15_len = 0
        for name in tail_fields:
            if name not in key_common:
                raise SystemExit(f"{model_id}: missing tail field {name} in keyWriteCommon")
            key_space15_len += len(key_common[name])
        key_table_len = key_records * 4
        key_wire_len = key_table_len + key_space15_len + 2
        if key_wire_len > 512:
            raise SystemExit(f"{model_id}: key wire length {key_wire_len} exceeds 512")

        # Board layout mirrors `scripts/generate_models.py` layout generation.
        board = data["layouts"][model_id]["board"]
        key_names = [field["n"] for field in schema["keyList"]]
        layout_out = []
        row = 0
        prev_right = 0
        row_first = True
        for index, key in enumerate(board):
            name = key["key"]
            if name not in key_names:
                continue
            if index > 0 and name in gm.ROW_STARTS:
                row += 1
                prev_right = 0
                row_first = True
            slot = key_names.index(name)
            if model_id == "G75_Pro" and len(layout_out) < len(g75_labels):
                label = g75_labels[len(layout_out)]
                is_modifier = g75_mods[len(layout_out)]
            else:
                label = key["name"]
                first = label[:1]
                rest = label[1:]
                is_fn_key = first == "F" and rest.isdigit()
                is_modifier = label not in ("Fn",) and (
                    len(label) > 1 and not is_fn_key
                ) or label in ("↑", "↓", "←", "→")
            margin_left = 0 if row_first else key["left"] + prev_right
            layout_out.append(
                {
                    "slot": slot,
                    "row": row,
                    "label": label,
                    "width": key["width"],
                    "marginLeft": margin_left,
                    "isModifier": is_modifier,
                    "defaultCode": key["def"],
                    "defaultFnCode": key["fn"],
                }
            )
            prev_right = key.get("right", 0)
            row_first = False

        models.append(
            {
                "id": model_id,
                "displayName": model_id.replace("_", " "),
                "verified": model_id in VERIFIED,
                "wirelessSignature": signature_bytes,
                "wirelessSignatureHex": signature_hex,
                "reportId": 9 if model_id in GROUP_B else 6,
                "customLightMode": 19 if model_id in GROUP_B else 21,
                "macSwitchOn": 2 if model_id in MAC_SWITCH_TWO else 1,
                "supportsLatencyOne": model_id == "Z75",
                "usesDiscreteBrightness": model_id == "G75_Pro",
                "keyRecords": key_records,
                "keyTableLen": key_table_len,
                "keySpace15Len": key_space15_len,
                "keyWireLen": key_wire_len,
                "perfLen": 128,
                "perfPolling": perf.get("rateVal"),
                "perfLatency": perf["latencySwitch"],
                "perfLightType": perf["lightType"],
                "perfLightMode": perf["lightMode"],
                "perfWinLock": perf["winKeySwitch"],
                "perfSleep": perf["sleepTimeVal"],
                "perfMacSwitch": perf["macSwitch"],
                "perfMode": perf.get("mode"),
                "lightLen": light_len,
                "rgbLen": rgb_len,
                "ledCount": led_count,
                "effectSlots": effect_slots,
                "colorSlots": color_slots,
                "layout": layout_out,
            }
        )
    meta = {
        "schemaSource": data.get("source"),
        "schemaSha256": data.get("sha256"),
        "schemaFetched": data.get("fetched"),
        "generatedBy": "site/scripts/generate-web-data.py",
    }
    return models, meta


def emit(models: list[dict], meta: dict) -> str:
    lines = [
        "// Generated by `site/scripts/generate-web-data.py` from `assets/models.json`",
        "// and `assets/wireless_signatures.json`. Do not edit by hand.",
        "",
        "export interface EffectSlot {",
        "  mode: number;",
        "  brightness: number;",
        "}",
        "",
        "export interface ColorSlot {",
        "  mode: number;",
        "  offset: number;",
        "}",
        "",
        "export interface PhysicalKey {",
        "  slot: number;",
        "  row: number;",
        "  label: string;",
        "  width: number;",
        "  marginLeft: number;",
        "  isModifier: boolean;",
        "  defaultCode: readonly number[];",
        "  defaultFnCode: readonly number[];",
        "}",
        "",
        "export interface ModelSpec {",
        "  id: string;",
        "  displayName: string;",
        "  verified: boolean;",
        "  wirelessSignature: readonly number[];",
        "  wirelessSignatureHex: string;",
        "  reportId: number;",
        "  customLightMode: number;",
        "  macSwitchOn: number;",
        "  supportsLatencyOne: boolean;",
        "  usesDiscreteBrightness: boolean;",
        "  keyRecords: number;",
        "  keyTableLen: number;",
        "  keySpace15Len: number;",
        "  keyWireLen: number;",
        "  perfLen: number;",
        "  perfPolling: number | null;",
        "  perfLatency: number;",
        "  perfLightType: number;",
        "  perfLightMode: number;",
        "  perfWinLock: number;",
        "  perfSleep: number;",
        "  perfMacSwitch: number;",
        "  perfMode: number | null;",
        "  lightLen: number;",
        "  rgbLen: number;",
        "  ledCount: number;",
        "  effectSlots: readonly EffectSlot[];",
        "  colorSlots: readonly ColorSlot[];",
        "  layout: readonly PhysicalKey[];",
        "}",
        "",
        "export interface ModelDataMeta {",
        "  schemaSource: string | null;",
        "  schemaSha256: string | null;",
        "  schemaFetched: string | null;",
        "  generatedBy: string;",
        "}",
        "",
        f"export const MODEL_DATA_META: ModelDataMeta = {js(meta)};",
        "",
        "export const MODELS: readonly ModelSpec[] = [",
    ]
    for model in models:
        lines.append(f"  {js(model)},")
    lines += ["];", ""]
    return "\n".join(lines)


def main() -> None:
    models, meta = build_models()
    OUT_TS.parent.mkdir(parents=True, exist_ok=True)
    OUT_TS.write_text(emit(models, meta))
    print(f"wrote {OUT_TS} with {len(models)} models")


if __name__ == "__main__":
    main()
