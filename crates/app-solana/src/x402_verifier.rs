pub struct X402Challenge {
    pub payment_required: bool,
    pub recipient: String,
    pub amount_usdc: f64,
}

pub fn create_x402_challenge(recipient: &str, amount_usdc: f64) -> X402Challenge {
    X402Challenge {
        payment_required: true,
        recipient: recipient.to_string(),
        amount_usdc,
    }
}

pub fn verify_and_consume_x402_header(auth_header: &str) -> bool {
    // Simple verification check for header format x402-voucher <signature>
    auth_header.starts_with("x402-voucher ")
}
