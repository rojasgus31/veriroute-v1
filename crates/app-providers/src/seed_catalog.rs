pub struct ProviderInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub endpoint_url: &'static str,
    pub models: &'static [(&'static str, i64)], // (model_slug, cost_per_million_micros)
    pub is_free: bool,
}

pub const FREE_DEMO_PROVIDERS: &[ProviderInfo] = &[
    ProviderInfo {
        id: "openrouter-free",
        name: "OpenRouter Free Tier",
        endpoint_url: "https://openrouter.ai/api/v1",
        models: &[
            ("meta-llama/llama-3.2-3b-instruct:free", 0),
            ("google/gemma-2-9b-it:free", 0),
        ],
        is_free: true,
    },
    ProviderInfo {
        id: "groq-free",
        name: "Groq Free Tier",
        endpoint_url: "https://api.groq.com/openai/v1",
        models: &[
            ("llama-3.3-70b-versatile", 0),
            ("llama-3.1-8b-instant", 0),
        ],
        is_free: true,
    },
];

pub const MAINNET_PAID_PROVIDERS: &[ProviderInfo] = &[
    ProviderInfo {
        id: "together-ai",
        name: "Together AI",
        endpoint_url: "https://api.together.xyz/v1",
        models: &[
            ("meta-llama/Llama-3-70b-chat-hf", 200000), // $0.20 / 1M tokens
            ("meta-llama/Llama-3-8b-chat-hf", 50000),   // $0.05 / 1M tokens
        ],
        is_free: false,
    },
    ProviderInfo {
        id: "deepinfra",
        name: "DeepInfra",
        endpoint_url: "https://api.deepinfra.com/v1/openai",
        models: &[
            ("deepseek-ai/DeepSeek-V3", 150000),
        ],
        is_free: false,
    },
];
