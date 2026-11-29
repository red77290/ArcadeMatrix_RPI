use crate::core::config::ConfigSettings;
use crate::core::engine_contract::{ConfigType, ValidationPolicy};
use tracing::{info, warn};

pub struct SanitizeResult {
    pub modified: bool,
    pub defaults_injected: u16,
    pub values_clamped: u16,
    pub values_fallback: u16,
    pub invalid_instances: u16,
    pub keys_pruned: u16,
}

/// Instance config keys owned by the web UI rather than an engine schema:
/// `screen_title` is the free-form name on every screen card.
pub const UI_KEYS: &[&str] = &["screen_title"];

pub struct ConfigSanitizer;

impl ConfigSanitizer {
    pub fn sanitize_instances(config: &mut ConfigSettings) -> SanitizeResult {
        let mut result = SanitizeResult {
            modified: false,
            defaults_injected: 0,
            values_clamped: 0,
            values_fallback: 0,
            invalid_instances: 0,
            keys_pruned: 0,
        };

        // Normalize all rotation entries (e.g. migrate legacy fighter_overlay to overlays.fighter)
        for rot in &mut config.rotation {
            rot.normalize();
        }

        // Filter out instances that point to unknown engines (e.g. "fighter" or invalid IDs)
        let _before_inst_count = config.instances.len();
        config.instances.retain(|inst| {
            let valid = crate::core::registry::EngineRegistry::get_descriptor(&inst.engine_id).is_some();
            if !valid {
                warn!(
                    "Sanitizer: Unknown or unselectable engine_id '{}' for instance '{}' - removing instance",
                    inst.engine_id, inst.instance_id
                );
                result.invalid_instances += 1;
                result.modified = true;
            }
            valid
        });

        // Auto-recreate missing rotatable instances referenced by rotation entries so
        // valid playlist entries are never lost if an instance definition is missing.
        for rot in &config.rotation {
            if !config
                .instances
                .iter()
                .any(|i| i.instance_id == rot.instance_id)
            {
                if let Some(engine_id) = Self::infer_rotatable_engine_id(&rot.instance_id) {
                    info!(
                        "Sanitizer: Auto-creating missing instance '{}' for engine '{}'",
                        rot.instance_id, engine_id
                    );
                    config.instances.push(crate::core::config::EngineInstance {
                        instance_id: rot.instance_id.clone(),
                        engine_id,
                        config: std::collections::HashMap::new(),
                    });
                    result.modified = true;
                }
            }
        }

        for inst in &mut config.instances {
            // Find engine schema
            let engine_id = inst.engine_id.as_str();
            let desc = match crate::core::registry::EngineRegistry::get_descriptor(engine_id) {
                Some(d) => d,
                None => continue,
            };
            let schema = desc.schema;

            // Migrate legacy per-instance folder/variant keys on GIF instances to `playlists`
            // before schema defaults and unknown-key pruning run.
            if engine_id == "gifs" {
                let playlists_empty = inst
                    .config
                    .get("playlists")
                    .map(|s| s.trim().is_empty())
                    .unwrap_or(true);
                if playlists_empty {
                    let legacy = inst
                        .config
                        .get("folder")
                        .filter(|s| !s.trim().is_empty())
                        .cloned()
                        .or_else(|| {
                            inst.config
                                .get("variant")
                                .filter(|s| !s.trim().is_empty())
                                .cloned()
                        });
                    if let Some(val) = legacy {
                        inst.config.insert("playlists".to_string(), val);
                        result.modified = true;
                    }
                }
            }

            let valid_keys: std::collections::HashSet<String> =
                schema.fields.iter().map(|f| f.id.to_string()).collect();

            for field in &schema.fields {
                let key = field.id.to_string();
                if !inst.config.contains_key(&key) {
                    // Missing: inject default
                    inst.config
                        .insert(key.clone(), field.default_value.to_string());
                    result.defaults_injected += 1;
                    result.modified = true;
                    continue;
                }

                let val_str = inst.config.get(&key).unwrap().clone();

                // Validate based on the declared field type.
                match &field.field_type {
                    ConfigType::Integer => {
                        if let Ok(val) = val_str.parse::<i32>() {
                            let mut new_val = val;
                            let mut invalid = false;
                            if let Some(min) = field.min_val.and_then(|s| s.parse::<i32>().ok()) {
                                if new_val < min {
                                    new_val = min;
                                    invalid = true;
                                }
                            }
                            if let Some(max) = field.max_val.and_then(|s| s.parse::<i32>().ok()) {
                                if new_val > max {
                                    new_val = max;
                                    invalid = true;
                                }
                            }
                            if invalid {
                                Self::apply_bounds_policy(
                                    field,
                                    &key,
                                    new_val.to_string(),
                                    inst,
                                    &mut result,
                                );
                            }
                        } else {
                            Self::apply_parse_fallback(field, &key, inst, &mut result);
                        }
                    }
                    ConfigType::Float => {
                        if let Ok(val) = val_str.parse::<f64>() {
                            let mut new_val = val;
                            let mut invalid = false;
                            if let Some(min) = field.min_val.and_then(|s| s.parse::<f64>().ok()) {
                                if new_val < min {
                                    new_val = min;
                                    invalid = true;
                                }
                            }
                            if let Some(max) = field.max_val.and_then(|s| s.parse::<f64>().ok()) {
                                if new_val > max {
                                    new_val = max;
                                    invalid = true;
                                }
                            }
                            if invalid {
                                Self::apply_bounds_policy(
                                    field,
                                    &key,
                                    new_val.to_string(),
                                    inst,
                                    &mut result,
                                );
                            }
                        } else {
                            Self::apply_parse_fallback(field, &key, inst, &mut result);
                        }
                    }
                    ConfigType::Boolean => match val_str.trim().to_ascii_lowercase().as_str() {
                        "true" | "1" | "yes" | "on" => {
                            if val_str != "true" {
                                inst.config.insert(key.clone(), "true".to_string());
                                result.modified = true;
                            }
                        }
                        "false" | "0" | "no" | "off" => {
                            if val_str != "false" {
                                inst.config.insert(key.clone(), "false".to_string());
                                result.modified = true;
                            }
                        }
                        _ => {
                            inst.config
                                .insert(key.clone(), field.default_value.to_string());
                            result.values_fallback += 1;
                            result.modified = true;
                        }
                    },
                    ConfigType::Options => {
                        // Only statically-declared options can be validated. Values
                        // fetched from a dynamic `options_endpoint` are left as-is.
                        if let Some(opts) = &field.options {
                            let allowed: std::collections::HashSet<&str> =
                                opts.iter().map(|o| o.value).collect();

                            // Auto-heal dirty "val:label" inputs
                            let mut candidate = val_str.clone();
                            if !candidate.starts_with('%') && candidate.contains(':') {
                                if let Some((prefix, _)) = candidate.split_once(':') {
                                    let trimmed = prefix.trim();
                                    if !trimmed.is_empty() && allowed.contains(trimmed) {
                                        candidate = trimmed.to_string();
                                        inst.config.insert(key.clone(), candidate.clone());
                                        result.modified = true;
                                    }
                                }
                            }

                            let ok = if field.multiple {
                                // Multi-select is stored as a comma-separated list.
                                candidate
                                    .split(',')
                                    .map(|s| s.trim())
                                    .filter(|s| !s.is_empty())
                                    .all(|s| allowed.contains(s))
                            } else {
                                allowed.contains(candidate.as_str())
                            };
                            if !ok {
                                inst.config
                                    .insert(key.clone(), field.default_value.to_string());
                                result.values_fallback += 1;
                                result.modified = true;
                            }
                        }
                    }
                    ConfigType::String | ConfigType::FileAsset => {}
                }
            }

            // Prune keys that are no longer part of the engine schema (e.g. after an
            // OTA that removed or renamed a field). Keeps config.json aligned with the
            // current descriptor instead of carrying stale/obsolete values forever.
            // UI-level keys that every screen card can set (not part of any engine
            // schema) are kept too, as on ESP32.
            let before = inst.config.len();
            inst.config
                .retain(|k, _| valid_keys.contains(k) || UI_KEYS.contains(&k.as_str()));
            let pruned = before - inst.config.len();
            if pruned > 0 {
                result.keys_pruned += pruned as u16;
                result.modified = true;
            }
        }

        // Prune rotation entries that reference non-existent instances or engines with allow_rotation == false
        let valid_rot_instances: std::collections::HashSet<String> = config
            .instances
            .iter()
            .filter(|inst| {
                crate::core::registry::EngineRegistry::get_descriptor(&inst.engine_id)
                    .map(|d| d.capabilities.allow_rotation)
                    .unwrap_or(false)
            })
            .map(|inst| inst.instance_id.clone())
            .collect();

        let before_rot_len = config.rotation.len();
        config
            .rotation
            .retain(|r| valid_rot_instances.contains(&r.instance_id));
        if config.rotation.len() != before_rot_len {
            result.modified = true;
        }

        if result.modified {
            info!("[CONFIG] Sanitization completed: {} defaults injected, {} clamped, {} fallbacks, {} pruned, {} invalid instances.",
                  result.defaults_injected, result.values_clamped, result.values_fallback, result.keys_pruned, result.invalid_instances);
        }

        result
    }

    /// Apply the field's out-of-bounds policy (clamp to `bounded`, fall back to the
    /// declared default, or leave untouched for Reject/Accept).
    fn apply_bounds_policy(
        field: &crate::core::engine_contract::ConfigField,
        key: &str,
        bounded: String,
        inst: &mut crate::core::config::EngineInstance,
        result: &mut SanitizeResult,
    ) {
        match field.validation_policy {
            ValidationPolicy::Clamp => {
                inst.config.insert(key.to_string(), bounded);
                result.values_clamped += 1;
                result.modified = true;
            }
            ValidationPolicy::FallbackDefault => {
                inst.config
                    .insert(key.to_string(), field.default_value.to_string());
                result.values_fallback += 1;
                result.modified = true;
            }
            ValidationPolicy::Reject | ValidationPolicy::Accept => {}
        }
    }

    /// When a numeric value cannot be parsed at all, only a FallbackDefault policy
    /// can recover it (clamping is meaningless on a non-number).
    fn apply_parse_fallback(
        field: &crate::core::engine_contract::ConfigField,
        key: &str,
        inst: &mut crate::core::config::EngineInstance,
        result: &mut SanitizeResult,
    ) {
        if field.validation_policy == ValidationPolicy::FallbackDefault {
            inst.config
                .insert(key.to_string(), field.default_value.to_string());
            result.values_fallback += 1;
            result.modified = true;
        }
    }

    fn infer_rotatable_engine_id(instance_id: &str) -> Option<String> {
        if let Some(desc) = crate::core::registry::EngineRegistry::get_descriptor(instance_id) {
            if desc.capabilities.allow_rotation && desc.available {
                return Some(desc.metadata.id.to_string());
            }
            return None;
        }
        if let Some(stripped) = instance_id.strip_prefix("default_") {
            if let Some(desc) = crate::core::registry::EngineRegistry::get_descriptor(stripped) {
                if desc.capabilities.allow_rotation && desc.available {
                    return Some(desc.metadata.id.to_string());
                }
                return None;
            }
        }
        for (idx, _) in instance_id.rmatch_indices('_') {
            if idx > 0 {
                let candidate = &instance_id[..idx];
                if let Some(desc) = crate::core::registry::EngineRegistry::get_descriptor(candidate)
                {
                    if desc.capabilities.allow_rotation && desc.available {
                        return Some(desc.metadata.id.to_string());
                    }
                    return None;
                }
            }
        }
        None
    }
}
