use app_providers::ssrf_guard::{validate_provider_endpoint, SsrfError};

#[tokio::test]
async fn test_ssrf_rejections() {
    // Localhost http (testing our exception policy or rejection)
    assert!(matches!(validate_provider_endpoint("http://localhost:8080").await, Err(SsrfError::ForbiddenIp(_))));
    assert!(matches!(validate_provider_endpoint("http://127.0.0.1/api").await, Err(SsrfError::ForbiddenIp(_))));
    
    // Private RFC1918 IPs
    assert!(matches!(validate_provider_endpoint("https://10.0.0.1/model").await, Err(SsrfError::ForbiddenIp(_))));
    assert!(matches!(validate_provider_endpoint("https://192.168.1.50/").await, Err(SsrfError::ForbiddenIp(_))));
    assert!(matches!(validate_provider_endpoint("https://172.16.0.4/").await, Err(SsrfError::ForbiddenIp(_))));

    // Cloud metadata
    assert!(matches!(validate_provider_endpoint("https://169.254.169.254/latest/meta-data/").await, Err(SsrfError::ForbiddenIp(_))));

    // Non-HTTPS in production mode (or general strict policy)
    assert!(matches!(validate_provider_endpoint("http://api.together.xyz/v1").await, Err(SsrfError::InsecureProtocol(_))));

    // Valid external HTTPS domain
    assert!(validate_provider_endpoint("https://api.groq.com/v1").await.is_ok());
}
