//! Multi-model registry and active-model selection for MCHOSE keyboards.
//!
//! The registry covers the 18 models that share the BY/wired feature-report
//! protocol family (2.4 GHz report `0x13` and wired feature reports `0x06` /
//! `0x09`). Per-model layouts, performance byte offsets, key-layer sizes,
//! lighting tables and wireless signatures are generated into `model_data.rs`
//! from `assets/models.json` (MchoseHub reference schema).
//!
//! Only `G75_Pro` has been exercised on live hardware in this repository; all
//! other entries are schema-derived and carry `verified: false` so the UI can
//! label them as unverified.

use std::sync::RwLock;

#[path = "model_data.rs"]
mod data;

pub(crate) use data::MODELS;

/// Physical key geometry plus default layer codes, for one keyboard model.
#[derive(Clone, Copy)]
pub(crate) struct PhysicalKey {
    pub(crate) slot: usize,
    pub(crate) row: usize,
    pub(crate) label: &'static str,
    pub(crate) width: f32,
    pub(crate) margin_left: f32,
    pub(crate) is_modifier: bool,
    pub(crate) default_code: [u8; 4],
    pub(crate) default_fn_code: [u8; 4],
}

impl PhysicalKey {
    pub(crate) fn default_for_layer(self, layer: u8) -> [u8; 4] {
        match layer {
            0 => self.default_code,
            1 => self.default_fn_code,
            _ => [0, 0, 0, 0],
        }
    }
}

/// Performance-block brightness offset for a lighting effect mode. The packed
/// speed (high nibble) / multicolor (low nibble) byte sits at `brightness + 1`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct EffectSlot {
    pub(crate) mode: u8,
    pub(crate) brightness: usize,
}

/// Lighting color-table offset for a lighting effect mode.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ColorSlot {
    pub(crate) mode: u8,
    pub(crate) offset: usize,
}

/// Static per-model protocol description.
pub(crate) struct ModelSpec {
    pub(crate) id: &'static str,
    pub(crate) display_name: &'static str,
    pub(crate) wireless_signature: Option<[u8; 6]>,
    /// True only for a model exercised on live hardware in this repository.
    pub(crate) verified: bool,
    /// Wired feature-report ID (`0x06`, or `0x09` for the group-B models).
    pub(crate) report_id: u8,
    /// Custom per-key lighting mode (`0x15` = 21, or `0x13` = 19 for group B).
    pub(crate) custom_light_mode: u8,
    /// `macSwitch` value that enables Mac mode (2 for most, 1 for others).
    pub(crate) mac_switch_on: u8,
    /// Z75 alone exposes a distinct low-latency mode 1 via `perf[mode]`
    /// (MchoseHub `ProfileEditing.swift`).
    pub(crate) supports_latency_one: bool,
    /// Number of 4-byte key records (96, 102, 103, 113 or 126).
    pub(crate) key_records: usize,
    /// Mappable key table length in bytes (`key_records * 4`).
    pub(crate) key_table_len: usize,
    /// Bytes of zero/reserved `space15` padding between key table and fix.
    pub(crate) key_space15_len: usize,
    /// Full key-layer wire payload length (table + space15 + fix).
    pub(crate) key_wire_len: usize,
    /// Default `space15` bytes used when writing a key layer.
    pub(crate) key_space15: &'static [u8],
    /// Performance block length (128 bytes on every supported model).
    pub(crate) perf_len: usize,
    /// Trailing performance signature bytes (always `5a a5`).
    pub(crate) perf_fix: [u8; 2],
    /// Polling-rate byte offset (None on models without a polling selector).
    pub(crate) perf_polling: Option<usize>,
    pub(crate) perf_latency: usize,
    /// `lightType` byte (1 selects custom per-key lighting mode).
    pub(crate) perf_light_type: usize,
    /// `lightMode` byte (lighting effect index).
    pub(crate) perf_light_mode: usize,
    pub(crate) perf_win_lock: usize,
    pub(crate) perf_sleep: usize,
    pub(crate) perf_mac_switch: usize,
    /// Extra `mode` byte used for Z75/Z75S low-latency selection.
    pub(crate) perf_mode: Option<usize>,
    /// Lighting color table length (490 bytes, or 483 on group-B models).
    pub(crate) light_len: usize,
    /// Per-key RGB channel-plane block length (378 bytes).
    pub(crate) rgb_len: usize,
    /// Number of addressable per-key RGB LEDs (126).
    pub(crate) led_count: usize,
    pub(crate) effect_slots: &'static [EffectSlot],
    pub(crate) color_slots: &'static [ColorSlot],
    pub(crate) layout: &'static [PhysicalKey],
}

impl ModelSpec {
    pub(crate) fn by_id(id: &str) -> Option<&'static ModelSpec> {
        MODELS
            .iter()
            .find(|model| model.id.eq_ignore_ascii_case(id))
    }

    pub(crate) fn default_model() -> &'static ModelSpec {
        Self::by_id("G75_Pro").expect("G75_Pro registry entry missing")
    }

    /// Match a 6-byte (or longer, prefix) wireless model signature.
    pub(crate) fn by_wireless_signature(signature: &[u8]) -> Option<&'static ModelSpec> {
        if signature.len() < 6 {
            return None;
        }
        let prefix = &signature[..6];
        MODELS.iter().find(|model| {
            model
                .wireless_signature
                .is_some_and(|expected| expected == prefix)
        })
    }

    /// Resolve a model from a wired HID product string (for example
    /// "MCHOSE K99 V2", "MCHOSE G87 V2" or compact "K99V2"). Returns None when
    /// the string does not name a known model (the G75 Pro wired product string
    /// is "Gaming Keyboard", so wired fallback remains G75 Pro) or when two
    /// equal-length identifiers remain ambiguous.
    pub(crate) fn from_product_string(product: &str) -> Option<&'static ModelSpec> {
        fn tokens(input: &str) -> Vec<String> {
            input
                .to_uppercase()
                .replace("Z75S", "Z75_S")
                .split(|ch: char| !ch.is_ascii_alphanumeric())
                .filter(|part| !part.is_empty())
                .map(str::to_string)
                .collect()
        }
        // Separator-delimited identifiers (preferred), e.g. "G87 V2" /
        // "G87_V2". Match model tokens as an ordered subsequence so strings
        // like "G98 Pro V2" surface ambiguity instead of silently preferring
        // the first adjacent pair. Longer token sequences win ("V2" models
        // over base models).
        fn contains_subsequence(haystack: &[String], needle: &[String]) -> bool {
            let mut needle_idx = 0;
            for token in haystack {
                if needle.get(needle_idx) == Some(token) {
                    needle_idx += 1;
                    if needle_idx == needle.len() {
                        return true;
                    }
                }
            }
            false
        }
        let product_tokens = tokens(product);
        let mut matched: Vec<(&'static ModelSpec, usize)> = Vec::new();
        for model in MODELS {
            let needle = tokens(model.id);
            if needle.is_empty() || product_tokens.len() < needle.len() {
                continue;
            }
            if contains_subsequence(&product_tokens, &needle) {
                matched.push((model, needle.len()));
            }
        }
        if !matched.is_empty() {
            let max_len = matched.iter().map(|(_, len)| *len).max().unwrap_or(0);
            let mut best = matched
                .into_iter()
                .filter(|(_, len)| *len == max_len)
                .map(|(model, _)| model);
            let first = best.next()?;
            return if best.next().is_some() {
                None
            } else {
                Some(first)
            };
        }

        // Compact product strings without separators, e.g. "MCHOSEK99V2" or
        // "G75Pro". Compare alphanumeric-only identifiers, longest first.
        let compact_product: String = product_tokens.concat();
        let mut compact_matches: Vec<(&'static ModelSpec, usize)> = Vec::new();
        for model in MODELS {
            let needle: String = model
                .id
                .chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .collect::<String>()
                .to_uppercase();
            if needle.is_empty() || !compact_product.contains(&needle) {
                continue;
            }
            compact_matches.push((model, needle.len()));
        }
        if compact_matches.is_empty() {
            return None;
        }
        let max_len = compact_matches
            .iter()
            .map(|(_, len)| *len)
            .max()
            .unwrap_or(0);
        let mut best = compact_matches
            .into_iter()
            .filter(|(_, len)| *len == max_len)
            .map(|(model, _)| model);
        let first = best.next()?;
        if best.next().is_some() {
            None
        } else {
            Some(first)
        }
    }

    pub(crate) fn supports_mode(&self, mode: u8) -> bool {
        mode == 0
            || mode == self.custom_light_mode
            || self.effect_slots.iter().any(|slot| slot.mode == mode)
    }

    /// Brightness byte offset for a lighting mode, if the mode has a slot.
    pub(crate) fn light_slot(&self, mode: u8) -> Option<usize> {
        self.effect_slots
            .iter()
            .find(|slot| slot.mode == mode)
            .map(|slot| slot.brightness)
    }

    /// Lighting color-table offset for a lighting mode, if it supports color.
    pub(crate) fn color_offset(&self, mode: u8) -> Option<usize> {
        self.color_slots
            .iter()
            .find(|slot| slot.mode == mode)
            .map(|slot| slot.offset)
    }

    pub(crate) fn effect_modes(&self) -> Vec<u8> {
        let mut modes: Vec<u8> = self.effect_slots.iter().map(|slot| slot.mode).collect();
        modes.push(0);
        modes.push(self.custom_light_mode);
        modes.sort_unstable();
        modes.dedup();
        modes
    }

    /// G75 Pro reports discrete brightness levels `1..=9` (live hardware and
    /// `factory.json` default to `9`, matching the community MChoseBar app).
    /// Other schema-derived models keep the MchoseHub `0..=100%` scale until
    /// their native step counts are verified on real hardware.
    pub(crate) fn uses_discrete_brightness(&self) -> bool {
        self.id == "G75_Pro"
    }

    pub(crate) fn brightness_presets(&self) -> &'static [u8] {
        if self.uses_discrete_brightness() {
            &[1, 2, 3, 4, 5, 6, 7, 8, 9]
        } else {
            &[0, 20, 40, 60, 80, 100]
        }
    }

    pub(crate) fn format_brightness(&self, value: u8) -> String {
        if self.uses_discrete_brightness() {
            if (1..=9).contains(&value) {
                format!("{value} / 9")
            } else {
                format!("{value} (raw)")
            }
        } else {
            format!("{value}%")
        }
    }

    pub(crate) fn format_brightness_compact(&self, value: u8) -> String {
        if self.uses_discrete_brightness() {
            if (1..=9).contains(&value) {
                format!("{value}/9")
            } else {
                format!("{value} (raw)")
            }
        } else {
            format!("{value}%")
        }
    }

    /// Build the wire payload for one key layer from its key table
    /// (`key_table_len` bytes). Uses the model's reserved `space15` defaults
    /// and the `5a a5` fix trailer, matching MchoseHub `Profile.compileWrites`.
    pub(crate) fn build_key_write_payload(&self, table: &[u8]) -> Result<Vec<u8>, String> {
        if table.len() != self.key_table_len {
            return Err(format!(
                "Key table length {} does not match {} layout ({} bytes).",
                table.len(),
                self.display_name,
                self.key_table_len
            ));
        }
        if self.key_table_len + self.key_space15_len + 2 != self.key_wire_len
            || self.key_space15_len != self.key_space15.len()
        {
            return Err(format!(
                "Model registry inconsistency for {} key-layer layout.",
                self.display_name
            ));
        }
        let mut payload = Vec::with_capacity(self.key_wire_len);
        payload.extend_from_slice(table);
        payload.extend_from_slice(self.key_space15);
        payload.extend_from_slice(&[0x5a, 0xa5]);
        Ok(payload)
    }

    /// Validate a performance block's length, trailer signature and brightness
    /// range for this model.
    pub(crate) fn validate_performance_block(&self, block: &[u8]) -> Result<(), String> {
        if block.len() != self.perf_len {
            return Err(format!(
                "Unexpected performance block size {} (expected {}).",
                block.len(),
                self.perf_len
            ));
        }
        let fix_at = self.perf_len.saturating_sub(2);
        if block.get(fix_at..self.perf_len) != Some(self.perf_fix.as_slice()) {
            return Err(
                "This keyboard did not return the verified performance-block signature.".into(),
            );
        }
        if block.len() <= self.perf_light_mode {
            return Err("Performance block is too short for the lightMode field.".into());
        }
        let mode = block[self.perf_light_mode];
        if let Some(slot) = self.light_slot(mode)
            && let Some(value) = block.get(slot)
            && *value > 100
        {
            return Err(format!(
                "Brightness value {value} is outside the supported 0–100 range."
            ));
        }
        Ok(())
    }

    pub(crate) fn key_for_slot(&self, slot: usize) -> Option<&'static PhysicalKey> {
        self.layout.iter().find(|key| key.slot == slot)
    }
}

#[derive(Clone, Copy)]
struct ActiveState {
    model: Option<&'static ModelSpec>,
    detected: bool,
}

static ACTIVE: RwLock<ActiveState> = RwLock::new(ActiveState {
    model: None,
    detected: false,
});

/// The model currently applied to hardware operations and UI layout.
/// Falls back to the verified G75 Pro profile until a model is detected.
pub(crate) fn active() -> &'static ModelSpec {
    ACTIVE
        .read()
        .ok()
        .and_then(|state| state.model)
        .unwrap_or_else(ModelSpec::default_model)
}

/// True when the active model was resolved from a live wireless signature or
/// wired product string rather than from the default fallback.
pub(crate) fn active_is_detected() -> bool {
    ACTIVE.read().map(|state| state.detected).unwrap_or(false)
}

pub(crate) fn set_active(model: &'static ModelSpec, detected: bool) {
    if let Ok(mut state) = ACTIVE.write() {
        state.model = Some(model);
        state.detected = detected;
    }
}

pub(crate) fn reset_active() {
    if let Ok(mut state) = ACTIVE.write() {
        state.model = None;
        state.detected = false;
    }
}

/// Resolve and apply a model from a wireless signature. Returns None (leaving
/// the active model unchanged) when the signature is not in the registry.
pub(crate) fn apply_wireless_signature(signature: &[u8]) -> Option<&'static ModelSpec> {
    let model = ModelSpec::by_wireless_signature(signature)?;
    set_active(model, true);
    Some(model)
}

/// Resolve and apply a model from a wired product string. Returns None when
/// the string does not name a known model.
pub(crate) fn apply_product_string(product: &str) -> Option<&'static ModelSpec> {
    let model = ModelSpec::from_product_string(product)?;
    set_active(model, true);
    Some(model)
}

#[cfg(test)]
pub(crate) static ACTIVE_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_covers_18_models_with_valid_layouts() {
        assert_eq!(MODELS.len(), 18);
        for model in MODELS {
            assert_eq!(model.perf_len, 128);
            assert_eq!(model.key_table_len, model.key_records * 4);
            assert_eq!(
                model.key_wire_len,
                model.key_table_len + model.key_space15_len + 2
            );
            assert!(model.key_wire_len <= 512);
            assert_eq!(model.key_space15.len(), model.key_space15_len);
            assert!(!model.layout.is_empty());
            for key in model.layout {
                assert!(
                    key.slot < model.key_records,
                    "{} slot out of range",
                    model.id
                );
                assert!(key.row < 6);
                assert!(key.default_code.len() == 4 && key.default_fn_code.len() == 4);
            }
            let rows: std::collections::BTreeSet<usize> =
                model.layout.iter().map(|key| key.row).collect();
            assert_eq!(rows.len(), 6, "{} should have 6 rows", model.id);
            for slot in model.effect_slots {
                assert!(
                    slot.brightness + 1 < model.perf_len,
                    "{} mode {} slot out of range",
                    model.id,
                    slot.mode
                );
                assert!(model.supports_mode(slot.mode));
            }
            for color in model.color_slots {
                assert!(
                    color.offset + 3 <= model.light_len,
                    "{} color mode {} outside light table",
                    model.id,
                    color.mode
                );
            }
            assert!(model.supports_mode(model.custom_light_mode));
            assert_eq!(model.light_slot(model.custom_light_mode), None);
        }
    }

    #[test]
    fn g75_pro_profile_matches_verified_hardware() {
        let model = ModelSpec::by_id("G75_Pro").unwrap();
        assert!(model.verified);
        assert_eq!(model.report_id, 6);
        assert_eq!(model.custom_light_mode, 21);
        assert_eq!(model.mac_switch_on, 2);
        assert_eq!(model.key_records, 96);
        assert_eq!(model.key_table_len, 384);
        assert_eq!(model.key_wire_len, 512);
        assert_eq!(model.perf_polling, Some(1));
        assert_eq!(model.perf_latency, 3);
        assert_eq!(model.perf_light_type, 9);
        assert_eq!(model.perf_light_mode, 10);
        assert_eq!(model.perf_win_lock, 15);
        assert_eq!(model.perf_sleep, 24);
        assert_eq!(model.perf_mac_switch, 27);
        assert_eq!(model.light_len, 490);
        assert_eq!(model.rgb_len, 378);
        assert_eq!(model.led_count, 126);
        assert_eq!(model.light_slot(1), Some(58));
        assert_eq!(model.light_slot(13), Some(82));
        assert_eq!(model.color_offset(1), Some(21));
        assert_eq!(model.color_offset(13), Some(273));
        assert_eq!(model.layout.len(), 82);
        assert_eq!(model.key_for_slot(9).unwrap().label, "A");
        assert_eq!(model.key_for_slot(34).unwrap().label, "B");
    }

    #[test]
    fn group_b_profile_uses_report_id_9_and_custom_mode_19() {
        let model = ModelSpec::by_id("G87_V2").unwrap();
        assert!(!model.verified);
        assert_eq!(model.report_id, 9);
        assert_eq!(model.custom_light_mode, 19);
        assert_eq!(model.mac_switch_on, 1);
        assert_eq!(model.key_records, 126);
        assert_eq!(model.key_table_len, 504);
        assert_eq!(model.key_wire_len, 510);
        assert_eq!(model.light_len, 483);
        assert_eq!(model.perf_polling, None);
        assert_eq!(model.perf_latency, 2);
        assert_eq!(model.perf_mac_switch, 4);
        assert_eq!(model.perf_sleep, 9);
        assert_eq!(model.perf_win_lock, 11);
        assert_eq!(model.perf_light_type, 32);
        assert_eq!(model.perf_light_mode, 33);
        assert!(model.supports_mode(14));
        assert!(!model.supports_mode(13));
        assert!(!model.supports_mode(21));
        assert!(model.supports_mode(19));
        assert_eq!(model.color_offset(14), Some(294));
        assert_eq!(model.color_offset(13), None);
    }

    #[test]
    fn signatures_and_product_strings_resolve_models() {
        let _guard = ACTIVE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let g75 = apply_wireless_signature(&[0x03, 0x00, 0x00, 0x00, 0x01, 0x15]);
        assert_eq!(g75.unwrap().id, "G75_Pro");
        assert!(active_is_detected());
        let g87v2 = ModelSpec::by_wireless_signature(&[0x0A, 0x00, 0x00, 0x00, 0x00, 0x34, 1, 0]);
        assert_eq!(g87v2.unwrap().id, "G87_V2");
        assert!(ModelSpec::by_wireless_signature(&[0x03, 0x00, 0x00, 0x00, 0x00, 0x00]).is_none());

        assert_eq!(
            ModelSpec::from_product_string("MCHOSE G75 Pro").unwrap().id,
            "G75_Pro"
        );
        assert_eq!(
            ModelSpec::from_product_string("MCHOSE K99 V2").unwrap().id,
            "K99_V2"
        );
        assert_eq!(
            ModelSpec::from_product_string("MCHOSE Z75S").unwrap().id,
            "Z75S"
        );
        assert!(ModelSpec::from_product_string("BY Tech Gaming Keyboard").is_none());
        reset_active();
    }

    #[test]
    fn registry_entries_all_resolve_from_their_display_name_and_signature() {
        let mut signatures = std::collections::BTreeSet::new();
        for model in MODELS {
            let product = format!("MCHOSE {}", model.display_name);
            assert_eq!(
                ModelSpec::from_product_string(&product).map(|entry| entry.id),
                Some(model.id),
                "product string {product:?}"
            );
            let signature = model
                .wireless_signature
                .expect("every model needs a wireless signature");
            assert!(
                signatures.insert(signature),
                "duplicate wireless signature for {}",
                model.id
            );
            assert_eq!(
                ModelSpec::by_wireless_signature(&signature).map(|entry| entry.id),
                Some(model.id)
            );
        }
        assert_eq!(signatures.len(), 18);
        assert_eq!(
            ModelSpec::from_product_string("MCHOSE G87 V2 Wired Keyboard")
                .unwrap()
                .id,
            "G87_V2"
        );
        assert_eq!(
            ModelSpec::from_product_string("mchose g98 pro").unwrap().id,
            "G98_Pro"
        );
        assert_eq!(
            ModelSpec::from_product_string("MCHOSE GX87").unwrap().id,
            "GX87"
        );
        assert_eq!(
            ModelSpec::from_product_string("MCHOSE GX87 V2").unwrap().id,
            "GX87_V2"
        );
        assert_eq!(
            ModelSpec::from_product_string("MCHOSE K99V2").unwrap().id,
            "K99_V2"
        );
        assert_eq!(
            ModelSpec::from_product_string("MCHOSEG75PRO").unwrap().id,
            "G75_Pro"
        );
        // Ambiguous equal-length identifiers (G98_Pro vs G98_V2) must not guess.
        assert!(ModelSpec::from_product_string("MCHOSE G98 Pro V2").is_none());
    }

    #[test]
    fn mac_switch_values_and_latency_modes_follow_reference() {
        let expected_two = [
            "G87", "G98", "X75", "G75_Pro", "G75_V2", "KX75", "GX87", "GX87_V2",
        ];
        for model in MODELS {
            let expected = if expected_two.contains(&model.id) {
                2
            } else {
                1
            };
            assert_eq!(model.mac_switch_on, expected, "{}", model.id);
        }
        let z75 = ModelSpec::by_id("Z75").unwrap();
        assert!(z75.supports_latency_one);
        assert!(z75.perf_mode.is_some());
        let z75s = ModelSpec::by_id("Z75S").unwrap();
        assert!(!z75s.supports_latency_one);
        assert!(z75s.perf_mode.is_some());
    }

    #[test]
    fn key_write_payload_includes_space15_and_fix() {
        let model = ModelSpec::by_id("G98_V2").unwrap();
        let table = vec![0u8; model.key_table_len];
        let payload = model.build_key_write_payload(&table).unwrap();
        assert_eq!(payload.len(), model.key_wire_len);
        assert_eq!(&payload[payload.len() - 2..], &[0x5a, 0xa5]);
        let space = &payload[model.key_table_len..model.key_table_len + model.key_space15_len];
        assert_eq!(space, model.key_space15);
        assert!(
            ModelSpec::by_id("G75_Pro")
                .unwrap()
                .build_key_write_payload(&[0u8; 10])
                .is_err()
        );
    }

    #[test]
    fn performance_validation_rejects_bad_trailer() {
        let model = ModelSpec::by_id("G75_Pro").unwrap();
        let mut block = vec![0u8; 128];
        block[126] = 0x5a;
        block[127] = 0xa5;
        assert!(model.validate_performance_block(&block).is_ok());
        block[127] = 0;
        assert!(model.validate_performance_block(&block).is_err());
        assert!(model.validate_performance_block(&[0u8; 127]).is_err());
    }

    #[test]
    fn performance_validation_checks_active_effect_brightness_range() {
        let model = ModelSpec::by_id("G75_Pro").unwrap();
        let mut block = vec![0u8; 128];
        block[126..].copy_from_slice(&[0x5a, 0xa5]);
        block[model.perf_light_mode] = 1;
        let slot = model.light_slot(1).expect("steady mode has a slot");
        block[slot] = 100;
        assert!(model.validate_performance_block(&block).is_ok());
        block[slot] = 101;
        assert!(model.validate_performance_block(&block).is_err());

        let group_b = ModelSpec::by_id("G87_V2").unwrap();
        let mut block_b = vec![0u8; 128];
        block_b[126..].copy_from_slice(&[0x5a, 0xa5]);
        block_b[group_b.perf_light_mode] = 1;
        let slot_b = group_b.light_slot(1).expect("steady mode has a slot");
        block_b[slot_b] = 100;
        assert!(group_b.validate_performance_block(&block_b).is_ok());
        block_b[slot_b] = 101;
        assert!(group_b.validate_performance_block(&block_b).is_err());
    }

    #[test]
    fn brightness_scale_matches_g75_pro_discrete_levels() {
        let g75 = ModelSpec::by_id("G75_Pro").unwrap();
        assert!(g75.uses_discrete_brightness());
        assert_eq!(g75.brightness_presets(), &[1, 2, 3, 4, 5, 6, 7, 8, 9]);
        assert_eq!(g75.format_brightness(9), "9 / 9");
        assert_eq!(g75.format_brightness_compact(9), "9/9");
        assert_eq!(g75.format_brightness(100), "100 (raw)");
        assert_eq!(g75.format_brightness_compact(0), "0 (raw)");

        let g87_v2 = ModelSpec::by_id("G87_V2").unwrap();
        assert!(!g87_v2.uses_discrete_brightness());
        assert_eq!(g87_v2.brightness_presets(), &[0, 20, 40, 60, 80, 100]);
        assert_eq!(g87_v2.format_brightness(60), "60%");
    }
}
