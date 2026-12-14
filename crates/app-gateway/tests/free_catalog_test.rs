use app_gateway::free_catalog::is_verified_free;
use serde_json::json;

#[test]
fn incomplete_or_nonzero_pricing_is_not_verified_free() {
    assert!(!is_verified_free(
        &json!({"prompt": "0", "completion": "0"})
    ));
    assert!(!is_verified_free(
        &json!({"prompt": "0", "completion": "0.01"})
    ));
    assert!(!is_verified_free(&json!({})));
}

#[test]
fn complete_zero_pricing_is_free_but_unknown_fields_are_not() {
    let mut pricing = json!({
        "prompt": "0", "completion": "0", "request": "0",
        "image": "0", "web_search": "0", "internal_reasoning": "0",
        "input_cache_read": "0", "input_cache_write": "0",
        "audio": "0", "audio_output": "0", "image_output": "0",
        "image_token": "0", "input_audio_cache": "0", "input_cache_write_1h": "0"
    });
    assert!(is_verified_free(&pricing));
    pricing["new_fee"] = json!("1");
    assert!(!is_verified_free(&pricing));
}

#[test]
fn missing_audio_and_image_output_pricing_cannot_be_verified() {
    let pricing = json!({
        "prompt": "0", "completion": "0", "request": "0", "image": "0",
        "web_search": "0", "internal_reasoning": "0",
        "input_cache_read": "0", "input_cache_write": "0"
    });
    assert!(!is_verified_free(&pricing));
}
