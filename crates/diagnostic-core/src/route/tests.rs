use super::*;
fn selected(source: &str, next: &str, index: u32, luid: u64, metric: u32, scope: u32) -> RouteInfo {
    RouteInfo {
        source: source.parse().unwrap(),
        next_hop: next.parse().unwrap(),
        interface_index: index,
        interface_luid: luid,
        route_metric: metric,
        source_scope_id: scope,
    }
}
#[test]
fn twelve_destination_result_cases_preserve_os_selection_and_reject_invalid_sources() {
    // These are synthetic OS results, not a simulation of Windows route ranking.
    let cases = [
        (
            "v4 ethernet",
            "198.51.100.1",
            selected("192.0.2.2", "192.0.2.1", 1, 101, 10, 0),
            true,
            Some("192.0.2.1"),
        ),
        (
            "v6 selected",
            "2001:db8:2::1",
            selected("2001:db8:1::2", "2001:db8:1::1", 2, 102, 20, 0),
            true,
            Some("2001:db8:1::1"),
        ),
        (
            "on link",
            "192.0.2.9",
            selected("192.0.2.2", "0.0.0.0", 1, 101, 0, 0),
            true,
            None,
        ),
        (
            "wifi selected by OS",
            "203.0.113.1",
            selected("192.0.2.22", "192.0.2.21", 4, 104, 50, 0),
            true,
            Some("192.0.2.21"),
        ),
        (
            "split tunnel returned",
            "198.51.100.5",
            selected("192.0.2.42", "0.0.0.0", 5, 105, 1, 0),
            true,
            None,
        ),
        (
            "metric preserved",
            "198.51.100.6",
            selected("192.0.2.2", "192.0.2.1", 1, 101, 999, 0),
            true,
            Some("192.0.2.1"),
        ),
        (
            "scoped source",
            "2001:db8::4",
            selected("fe80::2", "fe80::1", 7, 107, 10, 7),
            true,
            None,
        ),
        (
            "unscoped source rejected",
            "2001:db8::5",
            selected("fe80::2", "fe80::1", 7, 107, 10, 0),
            false,
            None,
        ),
        (
            "family mismatch",
            "2001:db8::6",
            selected("192.0.2.2", "192.0.2.1", 1, 101, 10, 0),
            false,
            None,
        ),
        (
            "missing source",
            "198.51.100.7",
            selected("0.0.0.0", "192.0.2.1", 1, 101, 10, 0),
            false,
            None,
        ),
        (
            "missing interface",
            "198.51.100.8",
            selected("192.0.2.2", "192.0.2.1", 0, 0, 10, 0),
            false,
            None,
        ),
        (
            "multicast next hop",
            "198.51.100.9",
            selected("192.0.2.2", "224.0.0.1", 1, 101, 10, 0),
            false,
            None,
        ),
    ];
    for (name, destination, route, valid, gateway_ip) in cases {
        let target = destination.parse().unwrap();
        assert_eq!(validate(target, &route).is_ok(), valid, "{name}");
        assert_eq!(
            gateway(target, &route).ok().map(|ip| ip.to_string()),
            gateway_ip.map(str::to_owned),
            "{name}"
        );
        let mut tracker = RouteTracker::default();
        assert!(tracker.update(valid.then_some(route.clone())));
        assert_eq!(tracker.epoch(), 1);
        assert!(!tracker.update(valid.then_some(route)));
    }
}
#[test]
fn route_change_index_reuse_denial_and_recovery_start_new_epochs() {
    let mut tracker = RouteTracker::default();
    let mut route = selected("192.0.2.2", "192.0.2.1", 1, 101, 10, 0);
    assert!(tracker.update(Some(route.clone())));
    assert_eq!(tracker.epoch(), 1);
    route.interface_luid = 202;
    assert!(tracker.update(Some(route.clone()))); // reused index
    route.next_hop = "192.0.2.254".parse().unwrap();
    assert!(tracker.update(Some(route.clone())));
    route.route_metric = 20;
    assert!(tracker.update(Some(route.clone())));
    assert!(tracker.update(None));
    assert_eq!(tracker.epoch(), 5); // no route / denied
    assert!(!tracker.update(None));
    assert!(tracker.update(Some(route)));
    assert_eq!(tracker.epoch(), 6);
}
#[test]
fn scoped_gateway_does_not_replace_the_external_destination() {
    let route = selected("2001:db8::2", "fe80::1", 1, 101, 0, 0);
    assert_eq!(
        gateway("2001:db8::9".parse().unwrap(), &route),
        Err(GatewayUnavailable::ScopedIpv6Unsupported)
    );
    assert!(validate("fe80::9".parse().unwrap(), &route).is_err());
}
