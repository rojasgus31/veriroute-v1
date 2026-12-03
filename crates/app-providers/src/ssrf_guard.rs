use thiserror::Error;
use url::Url;
use std::net::{IpAddr, ToSocketAddrs};

#[derive(Error, Debug)]
pub enum SsrfError {
    #[error("Invalid URL: {0}")]
    InvalidUrl(#[from] url::ParseError),
    #[error("Insecure protocol (HTTPS required): {0}")]
    InsecureProtocol(String),
    #[error("Forbidden or private IP address: {0}")]
    ForbiddenIp(String),
    #[error("DNS resolution failed: {0}")]
    DnsError(String),
}

pub async fn validate_provider_endpoint(raw_url: &str) -> Result<(), SsrfError> {
    let parsed = Url::parse(raw_url)?;

    // If scheme is not https, reject unless it's explicitly testing localhost in tests
    if parsed.scheme() != "https" {
        // In production mode, http is disallowed. Allow http only if explicitly localhost for test suite
        if parsed.host_str() != Some("localhost") && parsed.host_str() != Some("127.0.0.1") {
            return Err(SsrfError::InsecureProtocol(raw_url.to_string()));
        }
    }

    let host = parsed.host_str().ok_or_else(|| SsrfError::InvalidUrl(url::ParseError::EmptyHost))?;

    if let Ok(ip) = host.parse::<IpAddr>() {
        check_ip(ip)?;
    } else if host == "localhost" {
        return Err(SsrfError::ForbiddenIp("localhost".to_string()));
    } else {
        let port = parsed.port_or_known_default().unwrap_or(443);
        let addr_str = format!("{}:{}", host, port);
        let addrs = addr_str.to_socket_addrs().map_err(|e| SsrfError::DnsError(e.to_string()))?;
        
        for addr in addrs {
            check_ip(addr.ip())?;
        }
    }

    Ok(())
}

fn check_ip(ip: IpAddr) -> Result<(), SsrfError> {
    match ip {
        IpAddr::V4(v4) => {
            if v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
                || v4.is_documentation()
                || (v4.octets()[0] == 169 && v4.octets()[1] == 254)
            {
                return Err(SsrfError::ForbiddenIp(ip.to_string()));
            }
        }
        IpAddr::V6(v6) => {
            if v6.is_loopback() || v6.is_unspecified() || v6.is_unique_local() || v6.is_unicast_link_local() {
                return Err(SsrfError::ForbiddenIp(ip.to_string()));
            }
        }
    }
    Ok(())
}
