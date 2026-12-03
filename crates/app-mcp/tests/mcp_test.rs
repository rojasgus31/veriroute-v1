use app_mcp::get_registered_tools;

#[test]
fn test_mcp_tools_registration() {
    let tools = get_registered_tools();
    assert_eq!(tools.len(), 3);
    assert_eq!(tools[0].name, "verified_inference");
    assert_eq!(tools[1].name, "check_provider_truth");
    assert_eq!(tools[2].name, "check_credit_balance");
}
