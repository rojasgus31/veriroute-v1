use std::net::{Ipv4Addr, Ipv6Addr};

use crate::ProviderError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndpointPolicy {
    StrictHttps,
    AllowLocalLoopbackHttp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedEndpoint {
    pub normalized_url: String,
    pub scheme: String,
    pub host: String,
}

pub fn validate_provider_endpoint(
    raw_url: &str,
    policy: EndpointPolicy,
) -> Result<ValidatedEndpoint, ProviderError> {
    let trimmed = raw_url.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(ProviderError::InvalidEndpoint(
            "endpoint URL cannot be empty or contain whitespace/control characters".to_string(),
        ));
    }

    let (scheme, rest) = trimmed.split_once("://").ok_or_else(|| {
        ProviderError::InvalidEndpoint("endpoint URL must specify scheme".to_string())
    })?;

    let scheme_lower = scheme.to_ascii_lowercase();
    match (scheme_lower.as_str(), policy) {
        ("https", _) => {}
        ("http", EndpointPolicy::AllowLocalLoopbackHttp) => {}
        ("http", EndpointPolicy::StrictHttps) => {
            return Err(ProviderError::SsrfBlocked(
                "external provider endpoints must use HTTPS".to_string(),
            ));
        }
        _ => {
            return Err(ProviderError::InvalidEndpoint(format!(
                "unsupported URL scheme: {scheme}"
            )));
        }
    }

    if rest.contains('#') || rest.contains('?') {
        return Err(ProviderError::InvalidEndpoint(
            "provider base URL must not contain query parameters or fragments".to_string(),
        ));
    }

    let (authority, path_part) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, ""),
    };

    if authority.is_empty() || authority.contains('@') {
        return Err(ProviderError::SsrfBlocked(
            "missing host or disallowed userinfo credentials in authority".to_string(),
        ));
    }

    let host = extract_host(authority)?;
    let is_loopback = check_host_safety(&host)?;

    if is_loopback && policy != EndpointPolicy::AllowLocalLoopbackHttp {
        return Err(ProviderError::SsrfBlocked(format!(
            "loopback host disallowed under strict policy: {host}"
        )));
    }

    if scheme_lower == "http" && !is_loopback {
        return Err(ProviderError::SsrfBlocked(
            "plain HTTP is only permitted for local loopback dev runners".to_string(),
        ));
    }

    let clean_path = path_part.trim_end_matches('/');
    let normalized_url = format!("{scheme_lower}://{authority}{clean_path}");

    Ok(ValidatedEndpoint {
        normalized_url,
        scheme: scheme_lower,
        host,
    })
}

fn extract_host(authority: &str) -> Result<String, ProviderError> {
    if let Some(after_open) = authority.strip_prefix('[') {
        let (v6_str, remainder) = after_open.split_once(']').ok_or_else(|| {
            ProviderError::InvalidEndpoint("unclosed IPv6 bracket in host".to_string())
        })?;
        if !remainder.is_empty() {
            let port_str = remainder.strip_prefix(':').ok_or_else(|| {
                ProviderError::InvalidEndpoint("invalid characters after IPv6 host".to_string())
            })?;
            validate_port(port_str)?;
        }
        return Ok(v6_str.to_ascii_lowercase());
    }

    if let Some((host_part, port_part)) = authority.rsplit_once(':') {
        if host_part.contains(':') {
            return Err(ProviderError::InvalidEndpoint(
                "IPv6 literals must be enclosed in brackets".to_string(),
            ));
        }
        validate_port(port_part)?;
        if host_part.is_empty() {
            return Err(ProviderError::InvalidEndpoint("empty host".to_string()));
        }
        Ok(host_part.to_ascii_lowercase())
    } else {
        Ok(authority.to_ascii_lowercase())
    }
}

fn validate_port(port_str: &str) -> Result<u16, ProviderError> {
    let port: u16 = port_str
        .parse()
        .map_err(|_| ProviderError::InvalidEndpoint(format!("invalid port: {port_str}")))?;
    if port == 0 {
        return Err(ProviderError::InvalidEndpoint(
            "port 0 is not allowed".to_string(),
        ));
    }
    Ok(port)
}

/// Returns `Ok(true)` if the host is a local loopback address, `Ok(false)` if it is a safe
/// public host, or `Err(SsrfBlocked)` for private, link-local, unspecified, or internal hosts.
fn check_host_safety(host: &str) -> Result<bool, ProviderError> {
    if host == "localhost" || host.ends_with(".localhost") {
        return Ok(true);
    }

    if host.ends_with(".local")
        || host.ends_with(".internal")
        || host == "metadata"
        || !host.contains('.')
            && host.parse::<Ipv4Addr>().is_err()
            && host.parse::<Ipv6Addr>().is_err()
    {
        return Err(ProviderError::SsrfBlocked(format!(
            "internal or unqualified hostname blocked: {host}"
        )));
    }

    if let Ok(v4) = host.parse::<Ipv4Addr>() {
        return check_ipv4_safety(v4);
    }

    if let Ok(v6) = host.parse::<Ipv6Addr>() {
        if v6.is_loopback() {
            return Ok(true);
        }
        if let Some(mapped_v4) = v6.to_ipv4_mapped() {
            return check_ipv4_safety(mapped_v4);
        }
        let seg0 = v6.segments()[0];
        let is_unique_local = (seg0 & 0xfe00) == 0xfc00;
        let is_link_local = (seg0 & 0xffc0) == 0xfe80;
        if v6.is_unspecified() || v6.is_multicast() || is_unique_local || is_link_local {
            return Err(ProviderError::SsrfBlocked(format!(
                "non-public IPv6 address blocked: {v6}"
            )));
        }
        return Ok(false);
    }

    Ok(false)
}

fn check_ipv4_safety(v4: Ipv4Addr) -> Result<bool, ProviderError> {
    if v4.is_loopback() {
        return Ok(true);
    }
    let octets = v4.octets();
    let is_cgnat = octets[0] == 100 && (64..=127).contains(&octets[1]);
    if v4.is_private()
        || v4.is_link_local()
        || v4.is_unspecified()
        || v4.is_broadcast()
        || v4.is_multicast()
        || v4.is_documentation()
        || is_cgnat
    {
        return Err(ProviderError::SsrfBlocked(format!(
            "non-public IPv4 address blocked: {v4}"
        )));
    }
    Ok(false)
}
