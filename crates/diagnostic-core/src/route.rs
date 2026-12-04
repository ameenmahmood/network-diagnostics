//! Process destination-specific OS results; do not emulate Windows route ranking.
use diagnostic_model::{RouteInfo, ValidationError};
use std::net::IpAddr;

pub fn validate(target: IpAddr, route: &RouteInfo) -> Result<(), ValidationError> {
    let invalid = |reason: &str| Err(ValidationError(reason.into()));
    if target.is_unspecified()
        || target.is_multicast()
        || matches!(target,IpAddr::V4(ip) if ip.is_broadcast())
        || matches!(target,IpAddr::V6(ip) if ip.is_unicast_link_local())
    {
        return invalid("unsupported unscoped diagnostic destination");
    }
    if target.is_ipv4() != route.source.is_ipv4() || target.is_ipv4() != route.next_hop.is_ipv4() {
        return invalid("route address family mismatch");
    }
    if route.source.is_unspecified()
        || route.source.is_multicast()
        || matches!(route.source,IpAddr::V4(ip) if ip.is_broadcast())
    {
        return invalid("route has no usable unicast source");
    }
    if route.next_hop.is_multicast() || matches!(route.next_hop,IpAddr::V4(ip) if ip.is_broadcast())
    {
        return invalid("route has an invalid next hop");
    }
    if route.interface_index == 0 && route.interface_luid == 0 {
        return invalid("route has no interface identity");
    }
    if (route.source.is_ipv4() && route.source_scope_id != 0)
        || matches!(route.source,IpAddr::V6(ip) if ip.is_unicast_link_local() && route.source_scope_id==0)
    {
        return invalid("route source has an invalid scope");
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GatewayUnavailable {
    OnLink,
    ScopedIpv6Unsupported,
    InvalidRoute,
}
pub fn gateway(target: IpAddr, route: &RouteInfo) -> Result<IpAddr, GatewayUnavailable> {
    validate(target, route).map_err(|_| GatewayUnavailable::InvalidRoute)?;
    if route.next_hop.is_unspecified() {
        return Err(GatewayUnavailable::OnLink);
    }
    if matches!(route.next_hop,IpAddr::V6(ip) if ip.is_unicast_link_local()) {
        return Err(GatewayUnavailable::ScopedIpv6Unsupported);
    }
    Ok(route.next_hop)
}

#[derive(Default)]
pub struct RouteTracker {
    initialized: bool,
    current: Option<RouteInfo>,
    epoch: u64,
}
impl RouteTracker {
    pub fn update(&mut self, route: Option<RouteInfo>) -> bool {
        if self.initialized && self.current == route {
            return false;
        }
        self.initialized = true;
        self.epoch += 1;
        self.current = route;
        true
    }
    pub fn epoch(&self) -> u64 {
        self.epoch
    }
}

#[cfg(test)]
mod tests;
