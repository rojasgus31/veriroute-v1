pub fn build_fingerprint_request(model_slug: &str) -> serde_json::Value {
    serde_json::json!({
        "model": model_slug,
        "messages": [{"role": "user", "content": "Return the exact token phrase: VERIFIED_INFERENCE_CHECK"}],
        "temperature": 0.0,
        "seed": 42
    })
}
