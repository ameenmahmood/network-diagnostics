# Route processing and cooperative shutdown

Implemented in internal 0.1.3 within Phase 1. The coordinator now schedules destination-specific route lookups on bounded blocking workers instead of querying routes on its timer thread. A delayed lookup for one destination no longer stalls another destination's probes or the stop/deadline listener.

## Route and queue bounds

One route lookup per target may be outstanding. Lookups and probes share the existing two-worker-per-target/eight-worker-global ceiling; probes still require the four-starts/second, burst-four launch budget. A lookup result is validated for destination/source/next-hop family, usable source, interface identity and source scope before any echo is submitted. Destination ranking remains Windows' responsibility; this product does not replicate its route algorithm or choose the first adapter. [GetBestRoute2](https://learn.microsoft.com/en-us/windows/win32/api/netioapi/nf-netioapi-getbestroute2).

The launch budget accrues exact elapsed nanoseconds. Each start costs 250 ms of credit, and credit saturates at one second. An older elapsed reading leaves the refill point at its latest value. Tests exercise the exact refill boundary, repeated polls, stale readings and long idle intervals.

The Windows collector checks that credit immediately before the echo API invocation. Queued route results or workers cannot reserve credit for a later burst. A worker without credit records a skipped, unattempted slot. The short credit lock is released before the native call so another target can proceed. An expired deadline leaves credit available for other eligible work. Scheduling can still delay a worker after admission.

Each destination has independent route epochs, including availability loss/recovery, route metric changes and adapter-index reuse with a different LUID. Missing/denied routes yield explicit target-unavailable outcomes and native codes, without elevating or stopping an unrelated healthy destination. An on-link/tunnel route with no gateway produces no substitute. An IPv6 link-local next hop requires a destination scope the CLI cannot yet represent; `--gateway` skips it with an explanation while retaining the original external target.

The monitor observes coalesced route notifications on probe or one-second health wakes. The notification event gives the time the monitor observed it. Destination-specific route lookup still runs before each probe.

Due slots arriving while a target's lookup is still pending are compressed into one bounded pending range for that target, emitted as `skipped_range` with `reason: route_lookup_pending`. They count as missing measurements and interrupt full-window coverage; they are not timeouts or packet loss. These ranges have no invented path epoch. This also avoids assigning a later unsent slot an old epoch while an earlier delayed lookup eventually returns a new route. Replay reconciles the ranges with the same end-window accounting as other scheduler gaps.

## Stop and ownership contract

When stopping, the coordinator closes admission and drains owned workers through the usual completion loop. It can save a ready result while another native call is pending. The blocking gate barrier still applies when the coordinator is dropped before draining. A synthetic test controls both admitted calls and verifies that the ready reply reaches the writer before the other call is released.

A route worker checks stop and the collection deadline when it starts. Work that was still queued after either boundary records a cancelled observation with no echo attempt. A synthetic test holds the runtime's only blocking worker until stop is processed and checks that the route backend receives no call for the queued slot.

Normal stop, duration expiry, queue overflow/disconnection and fatal worker errors all close a shared submission gate and drain owned workers before returning. The gate rejects new admissions, permits admitted calls to run concurrently, and waits for their API invocation sections to return. It is not held while waiting for asynchronous IPv4 completion. Prepared/queued requests check the gate and deadline immediately before invocation; cancellation before invocation has null dispatch time and `not_attempted`. Requests already submitted retain their actual reply/timeout/error result even if completion follows stop.

Queue errors no longer return early through `?` while blocking workers remain. A panicked worker can leave its exact outcome unknown; the session becomes interrupted and no apparently complete terminal coverage record is fabricated. Missing final coverage is displayed as unknown for both unfinished and legacy recordings. Replay JSON now uses `coverage.status: unknown` instead of the earlier `unknown_legacy` name.

IPv4 keeps event-based echo submission with retained request/reply buffers until completion. Both documented pending indication forms are handled before parsing. IPv6 uses a synchronous `Icmp6SendEcho2` call on its independent worker, with a null event/callback: Microsoft documents that asynchronous IPv6 ignores `Timeout`. The synchronous form gives the configured timeout its documented meaning without serializing other targets. [IPv4 echo contract](https://learn.microsoft.com/en-us/windows/win32/api/icmpapi/nf-icmpapi-icmpsendecho2ex), [IPv6 timeout semantics](https://learn.microsoft.com/en-us/windows/win32/api/icmpapi/nf-icmpapi-icmp6sendecho2).

Native API invocation time is captured adjacent to the call under the gate and remains distinct from wire transmission. Exceptional errors after a known echo invocation retain that timestamp and `api_submitted`; pre-invocation errors/cancellation do not invent one. Ownership stays inside Windows collector code. Exceptional pending/wait failures retain potentially referenced buffers/handles and stop collection rather than risk use-after-free; this is not a no-leak guarantee under those failures.

After a zero-reply return outside the native pending path, the collector preserves recognized timeout and reachability results. A local error such as `IP_BUF_TOO_SMALL` records `submission_failed` with its invocation timestamp and native code. A zero reply count with no status also records a local submission failure. [IPv4 API return codes](https://learn.microsoft.com/en-us/windows/win32/api/icmpapi/nf-icmpapi-icmpsendecho2ex), [IPv6 API return codes](https://learn.microsoft.com/en-us/windows/win32/api/icmpapi/nf-icmpapi-icmp6sendecho2).

Shutdown is cooperative, with no `abort_all` or early freeing of native buffers. A started blocking task cannot be safely assumed cancelled by dropping/aborting its task handle. [Tokio blocking-task contract](https://docs.rs/tokio/latest/tokio/task/fn.spawn_blocking.html). An OS-blocked route query or native call may delay draining beyond the nominal timeout; a hard shutdown bound, native denial/cancellation race matrix and resource soak are still unverified. External abortion of the coordinator future is not a supported shutdown API. Forced process termination is handled separately by database crash recovery.

## Windows collector handle audit

| Operation | Ownership |
| --- | --- |
| Destination route lookup | The caller supplies route and source output storage. The collector retains no handle from the query. [GetBestRoute2](https://learn.microsoft.com/en-us/windows/win32/api/netioapi/nf-netioapi-getbestroute2) |
| Route watch | One notification registration per monitor. Drop cancels the registration outside the callback. The callback context stays alive until cancellation succeeds. [NotifyRouteChange2](https://learn.microsoft.com/en-us/windows/win32/api/netioapi/nf-netioapi-notifyroutechange2), [CancelMibChangeNotify2](https://learn.microsoft.com/en-us/windows/win32/api/netioapi/nf-netioapi-cancelmibchangenotify2) |
| IPv4 echo | Each attempt owns an ICMP handle and a completion event. They remain live through asynchronous completion. Only a successful event creation gets a cleanup owner. [CreateEventW](https://learn.microsoft.com/en-us/windows/win32/api/synchapi/nf-synchapi-createeventw), [CloseHandle](https://learn.microsoft.com/en-us/windows/win32/api/handleapi/nf-handleapi-closehandle) |
| IPv6 echo | Each attempt owns one ICMP handle. The synchronous request returns before that handle is closed on the normal path. [IcmpCloseHandle](https://learn.microsoft.com/en-us/windows/win32/api/icmpapi/nf-icmpapi-icmpclosehandle) |

The optional audit starts a fresh collector test process for each family order. It reports the total process handle count before and after warming each operation once, then after each of four repetitions. Actual echo starts are paced at least one second apart and use loopback only. The expired-deadline cases construct and release their handles without submitting an echo. The process count cannot identify individual handles. [GetProcessHandleCount](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-getprocesshandlecount).

```powershell
.\tools\dev.ps1 -CargoArgs @('test','-p','collector-windows','--test','handle_ownership','--locked','native_handle_ownership','--','--ignored','--exact','--nocapture')
.\tools\dev.ps1 -CargoArgs @('test','-p','collector-windows','--test','handle_ownership','--locked','native_handle_ownership_ipv6_first','--','--ignored','--exact','--nocapture')
```

On 2026-12-14, four fresh processes on Windows build 26300 ran in IPv4-first, IPv6-first, IPv6-first, IPv4-first order. Each process gained two handles after its first echo and two more after its second echo, whichever family ran first. The remaining eight echoes held at that count. Route lookup and route-watch warm-up also changed counts, and their repeated operations held at their respective warmed counts. Neither expired-deadline stage changed its count. The echo pattern follows first use in these runs. The exact handles and connection to the full recorder's later changes remain unresolved.

## Evidence and limits

- The opt-in Windows CLI discovery test checks `discover --for-target` for both loopback families. It matches the Windows-selected source and route interface to the software loopback adapter using the adapter LUID and the index for that address family. An unspecified next hop yields the explicit on-link result. The test retains only assertions, including that the temporary runtime stays empty. The raw adapter inventory stays out of test logs. [Windows route row contract](https://learn.microsoft.com/en-us/windows/desktop/api/netioapi/ns-netioapi-mib_ipforward_row2), [Windows adapter address fields](https://learn.microsoft.com/en-us/windows/win32/api/iptypes/ns-iptypes-ip_adapter_addresses_lh).
- On Windows build 26300 with a non-admin token, both CLI loopback routes matched `Find-NetRoute` for selected source, interface index and unspecified next hop. On 2026-12-13 the same three fields matched for two non-loopback destinations. Windows selected a default route in both families. See [repeatable comparison](#repeat-a-non-loopback-route-comparison).
- On the same host, a lookup for an address in a second IPv4 adapter's on-link subnet matched Windows for source, interface index and next hop. The selected interface differed from the IPv4 default-route interface and the next hop was unspecified. The comparison ran in Windows PowerShell and PowerShell 7 with only aggregate output.

- Twelve synthetic destination-result cases cover IPv4/IPv6, Ethernet/Wi-Fi and tunnel selections supplied by the fixture, on-link absence, metrics, source scope, missing source/interface and invalid family/next hop. Other tests exercise index reuse, route loss/recovery and scoped-gateway exclusion. These test processing of supplied OS results, not Windows route ranking or real VPN behavior.
- Nine actual-coordinator tests use synthetic backends for delayed routing, independent timeouts, denial, route-epoch changes, stop before/after submission, full/disconnected writer queues, post-submission failure and worker panic. Their emitted messages are checked through the strict replay loader where accounting is known. No packets are sent by those tests.
- Two portable gate tests verify concurrent admission, rejection after close and drain ordering. Native tests cover pending-return interpretation and closed/expired invocation gates without sending traffic.
- Explicit native loopback and isolated CLI export/replay/crash-recovery checks pass on the development machine. They do not establish external IPv6 timeout behavior, hardware/VPN correctness, actual Ctrl-C console delivery in every host, five-second shutdown under all OS failures, anti-cheat compatibility or observer overhead. Full N1/N2/N8 acceptance remains open.

## Windows Ctrl+C smoke check

Run the developer check with a debug build on Windows. Windows CI also runs it against the debug CLI.

```powershell
.\tools\dev.ps1 build --workspace --locked
$cli = Join-Path $env:LOCALAPPDATA 'NetworkDiagnosticDev\target\debug\network-diagnostic.exe'
python -B tools/windows_console_stop.py $cli
```

The check monitors only IPv4 and IPv6 loopback with a disposable runtime outside OneDrive. It waits for a persisted reply from each target before sending Ctrl+C. Windows broadcasts this event to the attached console. The detached test worker joins only the hidden console of its own CLI child and verifies that the console contains those two processes before sending the event. [Windows console event delivery](https://learn.microsoft.com/en-us/windows/console/generateconsolectrlevent), [console membership query](https://learn.microsoft.com/en-us/windows/console/getconsoleprocesslist).

The CLI must exit successfully within five seconds of the stop request and save one `user_stop` record with a window shorter than the planned duration. Strict replay must reconcile that recorded window. An early stop can be `completed` if its shortened window has full coverage. Missing due slots mark the session `interrupted`. This checks normal console delivery on loopback. Blocked native calls, other terminal hosts and broader cancellation races still require separate evidence.

## Repeat a non-loopback route comparison

Run from the repository root in PowerShell on Windows with the isolated development toolchain.

```powershell
.\tools\dev.ps1 build --workspace --locked
.\tools\compare_windows_routes.ps1
```

The helper compares the CLI's selected source, next hop and interface index with `Find-NetRoute` for `192.0.2.1` and `2001:db8::1`. These reserved documentation addresses are inputs to local route lookups only. The helper sends no probes and prints only the comparison flags and whether the Windows reference selected a default route. [Find-NetRoute](https://learn.microsoft.com/en-us/powershell/module/nettcpip/find-netroute?view=windowsserver2025-ps), [RFC 5737](https://www.rfc-editor.org/rfc/rfc5737.html), [RFC 3849](https://www.rfc-editor.org/rfc/rfc3849.html).

Exit 0 requires both matches. A differing field or unavailable lookup gives exit 1. Unavailable can reflect a lookup error or missing route, so it leaves the family unverified. If the network configuration changed during the comparison, repeat it after routes settle.

For a second-adapter check, set `$alternateDestination` to a host address within another adapter's existing on-link IPv4 subnet. Exclude addresses assigned to the test PC. The address can be unused because the check only looks up its route.

```powershell
.\tools\compare_windows_routes.ps1 -AlternateIPv4 $alternateDestination
```

The extra lookup must match the Windows reference, select an on-link subnet and use a different interface from the matched IPv4 default route. A same-interface on-link match or a default-route match for the extra destination gives exit 1. The script labels this destination `alternate-ipv4` in its output. Keep the address and raw route records local. [Windows next-hop semantics](https://learn.microsoft.com/en-us/powershell/module/nettcpip/get-netroute?view=windowsserver2025-ps#-nexthop).

The observed two-adapter result covers one Windows IPv4 topology. Split VPN routing, alternate IPv6 selections and external IPv6 reachability remain open.
