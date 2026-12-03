use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Debug)]
pub struct McpTool {
    pub name: String,
    pub description: String,
}

pub fn get_registered_tools() -> Vec<McpTool> {
    vec![
        McpTool {
            name: "verified_inference".to_string(),
            description: "Run verifiable AI inference through VeriRoute routing and credit settlement".to_string(),
        },
        McpTool {
            name: "check_provider_truth".to_string(),
            description: "Check provider trust score, canary breach status, and Solana attestations".to_string(),
        },
        McpTool {
            name: "check_credit_balance".to_string(),
            description: "Check current $CREDIT balance and TGE points for an API key".to_string(),
        },
    ]
}

#[tokio::main]
async fn main() {
    let tools = get_registered_tools();
    println!("{}", serde_json::to_string(&tools).unwrap());
}
