//! Conservative checks for catalog pricing.

use serde_json::Value;

/// Reject incomplete pricing: an absent optional price is not documented as free.
pub fn is_verified_free(pricing: &Value) -> bool {
    const REQUIRED: &[&str] = &[
        "prompt",
        "completion",
        "request",
        "image",
        "web_search",
        "internal_reasoning",
        "input_cache_read",
        "input_cache_write",
        "audio",
        "audio_output",
        "image_output",
        "image_token",
        "input_audio_cache",
        "input_cache_write_1h",
    ];
    let Some(fields) = pricing.as_object() else {
        return false;
    };
    let is_zero = |value: &Value| {
        value.as_str().is_some_and(|s| {
            !s.is_empty()
                && s.chars().any(|c| c == '0')
                && s.chars().all(|c| c == '0' || c == '.')
                && s.chars().filter(|&c| c == '.').count() <= 1
        })
    };
    REQUIRED
        .iter()
        .all(|key| fields.get(*key).is_some_and(is_zero))
        && fields.values().all(is_zero)
}
