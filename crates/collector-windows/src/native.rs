use diagnostic_core::{launch::LaunchGate, route as route_policy};
use diagnostic_model::{InterfaceInfo, Outcome, RouteInfo, SendState};
use std::{
    ffi::c_void,
    mem::size_of,
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
    ptr::{null, null_mut},
    sync::atomic::{AtomicBool, Ordering},
};
use windows_sys::Win32::{
    Foundation::*, NetworkManagement::IpHelper::*, Networking::WinSock::*, System::Threading::*,
};

#[derive(Debug, Clone)]
pub struct NativeError {
    pub operation: &'static str,
    pub code: u32,
    /// Echo invocation is known even when an exceptional wait fails afterward.
    pub echo_invoked_at: Option<std::time::Instant>,
}
impl std::fmt::Display for NativeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} failed (Windows error {})", self.operation, self.code)
    }
}
impl std::error::Error for NativeError {}

fn socket_address(ip: IpAddr, scope: u32) -> SOCKADDR_INET {
    match ip {
        IpAddr::V4(address) => SOCKADDR_INET {
            Ipv4: SOCKADDR_IN {
                sin_family: AF_INET,
                sin_addr: IN_ADDR {
                    S_un: IN_ADDR_0 {
                        S_addr: u32::from_ne_bytes(address.octets()),
                    },
                },
                ..Default::default()
            },
        },
        IpAddr::V6(address) => SOCKADDR_INET {
            Ipv6: SOCKADDR_IN6 {
                sin6_family: AF_INET6,
                sin6_addr: IN6_ADDR {
                    u: IN6_ADDR_0 {
                        Byte: address.octets(),
                    },
                },
                Anonymous: SOCKADDR_IN6_0 {
                    sin6_scope_id: scope,
                },
                ..Default::default()
            },
        },
    }
}

fn decode_address(address: &SOCKADDR_INET) -> (IpAddr, u32) {
    // SAFETY: callers supply a WinSock union from our constructor or Windows;
    // the family tag determines which initialized union member is read.
    unsafe {
        if address.si_family == AF_INET6 {
            (
                Ipv6Addr::from(address.Ipv6.sin6_addr.u.Byte).into(),
                address.Ipv6.Anonymous.sin6_scope_id,
            )
        } else {
            (
                Ipv4Addr::from(address.Ipv4.sin_addr.S_un.S_addr.to_ne_bytes()).into(),
                0,
            )
        }
    }
}

pub fn best_route(target: IpAddr) -> Result<RouteInfo, NativeError> {
    let destination = socket_address(target, 0);
    let mut route = MIB_IPFORWARD_ROW2::default();
    let mut source = SOCKADDR_INET::default();
    // SAFETY: all pointers reference initialized, correctly aligned stack
    // objects that outlive this synchronous query. Zero index means no constraint.
    let status =
        unsafe { GetBestRoute2(null(), 0, null(), &destination, 0, &mut route, &mut source) };
    if status != NO_ERROR {
        return Err(NativeError {
            operation: "GetBestRoute2",
            code: status,
            echo_invoked_at: None,
        });
    }
    let (source_address, source_scope_id) = decode_address(&source);
    // SAFETY: GetBestRoute2 initialized InterfaceLuid on successful return.
    let luid = unsafe { route.InterfaceLuid.Value };
    let result = RouteInfo {
        source: source_address,
        next_hop: decode_address(&route.NextHop).0,
        interface_index: route.InterfaceIndex,
        interface_luid: luid,
        route_metric: route.Metric,
        source_scope_id,
    };
    route_policy::validate(target, &result).map_err(|_| NativeError {
        operation: "GetBestRoute2(invalid_output)",
        code: ERROR_INVALID_DATA,
        echo_invoked_at: None,
    })?;
    Ok(result)
}

pub fn interfaces() -> Result<Vec<InterfaceInfo>, NativeError> {
    let mut bytes = 15_360u32;
    for _ in 0..4 {
        // u64 backing provides the alignment required by Windows adapter structs.
        let mut backing = vec![0u64; (bytes as usize).div_ceil(8)];
        let first = backing.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        // SAFETY: backing is writable, aligned and at least `bytes` bytes long.
        // Windows linked-list pointers remain valid while backing is retained.
        let code = unsafe {
            GetAdaptersAddresses(
                AF_UNSPEC as u32,
                GAA_FLAG_INCLUDE_GATEWAYS
                    | GAA_FLAG_SKIP_ANYCAST
                    | GAA_FLAG_SKIP_MULTICAST
                    | GAA_FLAG_SKIP_DNS_SERVER,
                null(),
                first,
                &mut bytes,
            )
        };
        if code == ERROR_BUFFER_OVERFLOW {
            if bytes > 4 * 1024 * 1024 {
                break;
            }
            continue;
        }
        if code == ERROR_NO_DATA {
            return Ok(vec![]);
        }
        if code != NO_ERROR {
            return Err(NativeError {
                operation: "GetAdaptersAddresses",
                code,
                echo_invoked_at: None,
            });
        }
        let mut result = vec![];
        let mut current = first;
        // SAFETY: successful Windows output is a linked list within the owned
        // backing allocation; all fields/strings are copied before it is freed.
        unsafe {
            while !current.is_null() {
                let item = &*current;
                let mut name_len = 0;
                if !item.FriendlyName.is_null() {
                    while name_len < 1024 && *item.FriendlyName.add(name_len) != 0 {
                        name_len += 1;
                    }
                }
                let name = if item.FriendlyName.is_null() {
                    String::new()
                } else {
                    String::from_utf16_lossy(std::slice::from_raw_parts(
                        item.FriendlyName,
                        name_len,
                    ))
                };
                let mut addresses = vec![];
                let mut unicast = item.FirstUnicastAddress;
                while !unicast.is_null() {
                    if let Some(address) = copy_socket(&(*unicast).Address) {
                        addresses.push(address);
                    }
                    unicast = (*unicast).Next;
                }
                let mut gateways = vec![];
                let mut gateway = item.FirstGatewayAddress;
                while !gateway.is_null() {
                    if let Some(address) = copy_socket(&(*gateway).Address) {
                        gateways.push(address);
                    }
                    gateway = (*gateway).Next;
                }
                result.push(InterfaceInfo {
                    index: item.Anonymous1.Anonymous.IfIndex,
                    ipv6_index: item.Ipv6IfIndex,
                    luid: item.Luid.Value,
                    name,
                    interface_type: item.IfType,
                    operational_status: item.OperStatus as u32,
                    addresses,
                    gateways,
                });
                current = item.Next;
            }
        }
        return Ok(result);
    }
    Err(NativeError {
        operation: "GetAdaptersAddresses(buffer limit)",
        code: ERROR_BUFFER_OVERFLOW,
        echo_invoked_at: None,
    })
}

unsafe fn copy_socket(socket: &SOCKET_ADDRESS) -> Option<String> {
    if socket.lpSockaddr.is_null() || socket.iSockaddrLength < size_of::<ADDRESS_FAMILY>() as i32 {
        return None;
    }
    let mut address = SOCKADDR_INET::default();
    // SAFETY: caller guarantees Windows returned SOCKET_ADDRESS pointer lifetime;
    // length/family are checked before copying into our own aligned union.
    unsafe {
        let size = match (*socket.lpSockaddr).sa_family {
            AF_INET => size_of::<SOCKADDR_IN>(),
            AF_INET6 => size_of::<SOCKADDR_IN6>(),
            _ => return None,
        };
        if socket.iSockaddrLength < size as i32 {
            return None;
        }
        std::ptr::copy_nonoverlapping(
            socket.lpSockaddr.cast::<u8>(),
            (&mut address as *mut SOCKADDR_INET).cast::<u8>(),
            size,
        );
    }
    let (ip, scope) = decode_address(&address);
    Some(if scope == 0 {
        ip.to_string()
    } else {
        format!("{ip}%{scope}")
    })
}

pub struct RouteWatch {
    handle: HANDLE,
    dirty: Box<AtomicBool>,
}
// SAFETY: callbacks access only AtomicBool. Ownership moves without relocating
// its Box allocation; the Windows notification handle is closed only by Drop.
unsafe impl Send for RouteWatch {}
impl RouteWatch {
    pub fn new() -> Result<Self, NativeError> {
        let dirty = Box::new(AtomicBool::new(false));
        let mut handle = null_mut();
        // SAFETY: boxed atomic has stable address through cancellation in Drop;
        // callback never dereferences the transient route pointer.
        let code = unsafe {
            NotifyRouteChange2(
                AF_UNSPEC,
                Some(route_changed),
                (&*dirty as *const AtomicBool).cast(),
                0,
                &mut handle,
            )
        };
        if code != NO_ERROR {
            return Err(NativeError {
                operation: "NotifyRouteChange2",
                code,
                echo_invoked_at: None,
            });
        }
        Ok(Self { handle, dirty })
    }
    pub fn changed(&self) -> bool {
        self.dirty.swap(false, Ordering::AcqRel)
    }
}
unsafe extern "system" fn route_changed(
    context: *const c_void,
    _: *const MIB_IPFORWARD_ROW2,
    _: MIB_NOTIFICATION_TYPE,
) {
    // SAFETY: context points to the retained atomic until synchronous cancellation
    // finishes; no allocation, panic, blocking, or pointer escape in callback.
    unsafe {
        (&*context.cast::<AtomicBool>()).store(true, Ordering::Release);
    }
}
impl Drop for RouteWatch {
    fn drop(&mut self) {
        // SAFETY: cancellation waits for outstanding callbacks, outside callback.
        let code = unsafe { CancelMibChangeNotify2(self.handle) };
        if code != NO_ERROR {
            // Retain callback context on exceptional cancellation failure rather
            // than allow a possible callback use-after-free. One watch/session.
            let leaked = std::mem::replace(&mut self.dirty, Box::new(AtomicBool::new(false)));
            std::mem::forget(leaked);
        }
    }
}

struct IcmpHandle(HANDLE);
impl Drop for IcmpHandle {
    fn drop(&mut self) {
        // SAFETY: handle was created by the ICMP API; all requests completed first.
        unsafe {
            IcmpCloseHandle(self.0);
        }
    }
}
struct EventHandle(HANDLE);
impl Drop for EventHandle {
    fn drop(&mut self) {
        // SAFETY: exclusively owned event handle; no pending request on normal drop.
        unsafe {
            CloseHandle(self.0);
        }
    }
}

#[derive(Debug)]
pub struct ProbeReply {
    pub outcome: Outcome,
    pub rtt_ms: Option<f64>,
    pub code: Option<u32>,
    pub send_state: SendState,
    pub api_invoked_at: Option<std::time::Instant>,
}
impl ProbeReply {
    fn at(mut self, instant: std::time::Instant) -> Self {
        self.api_invoked_at = Some(instant);
        self
    }
}

/// Event-based IPv4 / synchronous IPv6 on bounded workers. Callers must join
/// workers before exit, never abort them and free in-flight request buffers.
pub fn probe(
    target: IpAddr,
    route: &RouteInfo,
    timeout_ms: u32,
) -> Result<ProbeReply, NativeError> {
    probe_with_gate(target, route, timeout_ms, &LaunchGate::default(), None)
}

pub fn probe_with_gate(
    target: IpAddr,
    route: &RouteInfo,
    timeout_ms: u32,
    gate: &LaunchGate,
    deadline: Option<std::time::Instant>,
) -> Result<ProbeReply, NativeError> {
    if !(100..=2000).contains(&timeout_ms) || route_policy::validate(target, route).is_err() {
        return Err(NativeError {
            operation: "probe_configuration",
            code: ERROR_INVALID_PARAMETER,
            echo_invoked_at: None,
        });
    }
    if gate.is_closed() {
        return Ok(cancelled());
    }
    // SAFETY: native handle constructors require no caller-provided pointers.
    let handle = unsafe {
        if target.is_ipv4() {
            IcmpCreateFile()
        } else {
            Icmp6CreateFile()
        }
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(last_error("IcmpCreateFile"));
    }
    let icmp = IcmpHandle(handle);
    let event = if target.is_ipv4() {
        // SAFETY: default security, unnamed manual-reset event; no external pointers.
        let handle = unsafe { CreateEventW(null(), 1, 0, null()) };
        if handle.is_null() {
            return Err(last_error("CreateEventW"));
        }
        Some(EventHandle(handle))
    } else {
        None
    };
    let request = Box::new([0x4eu8; 32]);
    let mut reply = Box::new([0u64; 128]);
    let source = Box::new(socket_address(route.source, route.source_scope_id));
    let destination = Box::new(socket_address(target, 0));
    let reply_size = size_of_val(&*reply) as u32;
    // SAFETY: all handles, IP-family-specific addresses, 32-byte payload and
    // aligned 1024-byte reply allocation live until the request event completes.
    // No APC callback. A request never outlives this worker's owned buffers.
    let Some((count, code, api_invoked_at)) = gate
        .submit(|| {
            let api_invoked_at = std::time::Instant::now();
            if deadline.is_some_and(|end| api_invoked_at >= end) {
                return None;
            }
            // SAFETY: validation establishes matching address families. Owned
            // addresses and aligned request/reply buffers remain alive
            // through synchronous IPv6 return or asynchronous IPv4 completion.
            let count = unsafe {
                match target {
                    IpAddr::V4(address) => IcmpSendEcho2Ex(
                        icmp.0,
                        event.as_ref().unwrap().0,
                        None,
                        null(),
                        source.Ipv4.sin_addr.S_un.S_addr,
                        u32::from_ne_bytes(address.octets()),
                        request.as_ptr().cast(),
                        32,
                        null(),
                        reply.as_mut_ptr().cast(),
                        reply_size,
                        timeout_ms,
                    ),
                    IpAddr::V6(_) => Icmp6SendEcho2(
                        icmp.0,
                        // IPv6 asynchronous calls ignore Timeout per Microsoft. Use a
                        // bounded synchronous request on this independent owned worker.
                        null_mut(),
                        None,
                        null(),
                        &source.Ipv6,
                        &destination.Ipv6,
                        request.as_ptr().cast(),
                        32,
                        null(),
                        reply.as_mut_ptr().cast(),
                        reply_size,
                        timeout_ms,
                    ),
                }
            };
            // Capture the thread-local error before releasing the submission guard.
            let code = if count == 0 {
                // SAFETY: immediate thread-local error capture; no intervening API.
                unsafe { GetLastError() }
            } else {
                NO_ERROR
            };
            Some((count, code, api_invoked_at))
        })
        .flatten()
    else {
        return Ok(cancelled());
    };
    let pending = pending_request(count, code);
    if count == 0 && !pending {
        return Ok(classify_zero_replies(code).at(api_invoked_at));
    }
    if pending {
        let Some(event_handle) = event.as_ref() else {
            // A synchronous IPv6 request must not report pending. Fail closed
            // and retain ownership rather than free possibly referenced memory.
            std::mem::forget((icmp, event, request, reply, source, destination));
            return Err(NativeError {
                operation: "unexpected_ipv6_pending",
                code: ERROR_IO_PENDING,
                echo_invoked_at: Some(api_invoked_at),
            });
        };
        // SAFETY: retained event/buffers; native timeout is <=2000 ms. Waiting
        // for actual completion avoids freeing buffers on a user cancellation.
        let wait = unsafe { WaitForSingleObject(event_handle.0, INFINITE) };
        if wait != WAIT_OBJECT_0 {
            let mut error = last_error("pending_wait_failed");
            error.echo_invoked_at = Some(api_invoked_at);
            // Keep pending buffers/handles alive on exceptional wait failure;
            // caller treats this as fatal and ends collection, preventing growth.
            std::mem::forget((icmp, event, request, reply, source, destination));
            return Err(error);
        }
        // SAFETY: the signaled event means the owned buffer is ready to parse.
        let parsed = unsafe { IcmpParseReplies(reply.as_mut_ptr().cast(), reply_size) };
        if parsed == 0 {
            // SAFETY: immediate error retrieval for the parse operation.
            let mut result = classify_status(unsafe { GetLastError() }, SendState::ApiSubmitted);
            if result.outcome == Outcome::Reply {
                result.outcome = Outcome::LocalError;
            }
            return Ok(result.at(api_invoked_at));
        }
    }
    // SAFETY: successful request/parse initialized the response header. On x64
    // IPv4 parsing uses ICMP_ECHO_REPLY32, IPv6 uses ICMPV6_ECHO_REPLY_LH.
    let (status, rtt) = unsafe {
        if target.is_ipv4() {
            let value = &*reply.as_ptr().cast::<ICMP_ECHO_REPLY32>();
            (value.Status, value.RoundTripTime)
        } else {
            let value = &*reply.as_ptr().cast::<ICMPV6_ECHO_REPLY_LH>();
            (value.Status, value.RoundTripTime)
        }
    };
    let mut result = classify_status(status, SendState::ApiSubmitted);
    if result.outcome == Outcome::Reply {
        result.rtt_ms = Some(rtt as f64);
    }
    Ok(result.at(api_invoked_at))
}

fn pending_request(count: u32, code: u32) -> bool {
    count == ERROR_IO_PENDING || (count == 0 && code == ERROR_IO_PENDING)
}

fn last_error(operation: &'static str) -> NativeError {
    NativeError {
        operation,
        // SAFETY: thread-local last error retrieval has no preconditions.
        code: unsafe { GetLastError() },
        echo_invoked_at: None,
    }
}

fn classify_status(code: u32, send_state: SendState) -> ProbeReply {
    let outcome = match code {
        0 => Outcome::Reply,
        IP_REQ_TIMED_OUT => Outcome::Timeout,
        11002..=11005 | 11012 | 11013 | 11018 | 11040..=11045 => Outcome::Unreachable,
        _ => Outcome::LocalError,
    };
    ProbeReply {
        outcome,
        rtt_ms: None,
        code: (code != 0).then_some(code),
        send_state,
        api_invoked_at: None,
    }
}

fn classify_zero_replies(code: u32) -> ProbeReply {
    let mut result = classify_status(code, SendState::SubmissionFailed);
    // A zero reply count can carry a documented timeout or reachability result.
    // Other errors, including IP_BUF_TOO_SMALL, do not establish API submission.
    match result.outcome {
        Outcome::Timeout | Outcome::Unreachable => result.send_state = SendState::ApiSubmitted,
        _ => result.outcome = Outcome::LocalError,
    }
    result
}

fn cancelled() -> ProbeReply {
    ProbeReply {
        outcome: Outcome::Cancelled,
        rtt_ms: None,
        code: None,
        send_state: SendState::NotAttempted,
        api_invoked_at: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pending_status_forms_and_closed_or_expired_launches_are_explicit() {
        assert!(pending_request(0, ERROR_IO_PENDING));
        assert!(pending_request(ERROR_IO_PENDING, NO_ERROR));
        assert!(!pending_request(1, NO_ERROR));
        assert!(!pending_request(0, ERROR_ACCESS_DENIED));
        let route = RouteInfo {
            source: "127.0.0.1".parse().unwrap(),
            next_hop: "0.0.0.0".parse().unwrap(),
            interface_index: 1,
            interface_luid: 1,
            route_metric: 0,
            source_scope_id: 0,
        };
        let gate = LaunchGate::default();
        gate.close();
        let result =
            probe_with_gate("127.0.0.1".parse().unwrap(), &route, 1000, &gate, None).unwrap();
        assert_eq!(result.outcome, Outcome::Cancelled);
        assert_eq!(result.send_state, SendState::NotAttempted);
        assert!(result.api_invoked_at.is_none());
        let open = LaunchGate::default();
        let expired = probe_with_gate(
            "127.0.0.1".parse().unwrap(),
            &route,
            1000,
            &open,
            Some(std::time::Instant::now() - std::time::Duration::from_secs(1)),
        )
        .unwrap();
        assert_eq!(expired.outcome, Outcome::Cancelled);
        assert!(expired.api_invoked_at.is_none());
    }
    #[test]
    fn address_conversion_preserves_network_order_and_scope() {
        for ip in ["192.0.2.1", "2001:db8::1", "127.0.0.1", "::1"] {
            let ip: IpAddr = ip.parse().unwrap();
            let scope = if ip.is_ipv6() { 3 } else { 0 };
            assert_eq!(decode_address(&socket_address(ip, scope)), (ip, scope));
        }
    }
    #[test]
    fn local_errors_are_not_timeouts_or_unreachable() {
        assert_eq!(
            classify_status(ERROR_ACCESS_DENIED, SendState::SubmissionFailed).outcome,
            Outcome::LocalError
        );
        assert_eq!(
            classify_status(IP_REQ_TIMED_OUT, SendState::ApiSubmitted).outcome,
            Outcome::Timeout
        );
    }
    #[test]
    fn zero_replies_preserve_call_timing_and_distinguish_local_errors() {
        let invoked_at = std::time::Instant::now();
        for code in [NO_ERROR, ERROR_ACCESS_DENIED, IP_BUF_TOO_SMALL, u32::MAX] {
            let result = classify_zero_replies(code).at(invoked_at);
            assert_eq!(result.outcome, Outcome::LocalError);
            assert_eq!(result.send_state, SendState::SubmissionFailed);
            assert_eq!(result.code, (code != 0).then_some(code));
            assert_eq!(result.api_invoked_at, Some(invoked_at));
            assert_eq!(result.rtt_ms, None);
        }
        for (code, outcome) in [
            (IP_REQ_TIMED_OUT, Outcome::Timeout),
            (IP_DEST_HOST_UNREACHABLE, Outcome::Unreachable),
        ] {
            let result = classify_zero_replies(code).at(invoked_at);
            assert_eq!(result.outcome, outcome);
            assert_eq!(result.send_state, SendState::ApiSubmitted);
            assert_eq!(result.code, Some(code));
            assert_eq!(result.api_invoked_at, Some(invoked_at));
            assert_eq!(result.rtt_ms, None);
        }
    }

    #[test]
    #[ignore = "native loopback only; run explicitly, no third-party traffic"]
    fn native_loopback_ipv4_and_ipv6() {
        for ip in ["127.0.0.1", "::1"] {
            let target = ip.parse().unwrap();
            let route = best_route(target).unwrap();
            let result = probe(target, &route, 1000).unwrap();
            assert_eq!(result.outcome, Outcome::Reply);
            assert!(result.rtt_ms.is_some());
        }
    }
}
