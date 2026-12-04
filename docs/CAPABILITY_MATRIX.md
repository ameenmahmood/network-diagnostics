# Capability and root-cause matrix

Status: researched design, 2026-12-02. The initial Windows network discovery/route/ICMP slice is now implemented with loopback and limited live validation; see PHASE_1_VALIDATION.md. Other rows describe proposed sources, not implemented collectors. D = documented API capability, P = integration prototype required, E = experimental, U = potentially unavailable. “Standard” means intended standard-user collection subject to ACLs/policy; it is not a tested permission guarantee.

## Platform telemetry comparison

| Capability | Windows source / status | Future Linux source | Access / caveats |
| --- | --- | --- | --- |
| Interfaces, addresses, gateway candidates | GetAdaptersAddresses, GetIfTable2; D/P | rtnetlink, link statistics | Standard; no assumption first adapter is active |
| Destination-specific path/source | GetBestRoute2, route table, change notifications; D/P | rtnetlink routes/policy routing | Standard queries; VPN compartments/source binding need prototype |
| IPv4/IPv6 probes | IcmpSendEcho2Ex / Icmp6SendEcho2; D/P | Ping sockets where policy permits; raw sockets otherwise | Windows standard intended; Linux ping_group_range/CAP_NET_RAW varies |
| Wire-send timestamps and late packets | Not provided universally by basic echo API; U | Socket timestamp/capture path; P/E | Advanced instrumentation may need privilege, changes overhead/privacy |
| TCP connect / DNS / application tests | Winsock / DNS APIs; D/P | sockets/resolver APIs | Opt-in targets; connect includes server handling; DNS cache affects meaning |
| Interface bytes/errors/discards/link speed | IP Helper counters/notifications; D/P | rtnl_link_stats64, ethtool | Counter meaning/driver coverage varies; resets must be handled |
| TCP retransmissions / process flows | IP Helper aggregate counters; ETW for detail; P | proc/net, sock_diag, optional eBPF | Global ≠ game attribution; cross-user/process views may be denied |
| Wi-Fi signal/roam/current connection | Native Wi-Fi and notifications; D/P/U | nl80211 / NetworkManager | OS privacy/ACL and driver limits; no scanning by default |
| Total/per-core CPU | GetSystemTimes and PDH for per-core; D/P | proc/stat | Standard intended, interval/warm-up semantics; count processors correctly |
| Memory/commit/paging | GlobalMemoryStatusEx, performance info/PDH; D/P | proc/meminfo, vmstat, PSI | High usage alone is not pressure; hard faults are not all pagefile reads |
| Disk rates/latency/queues | PDH; per-process I/O APIs or targeted ETW; D/P | proc/diskstats, proc/PID/io, PSI | Some processes/counters denied; cached file I/O ≠ physical disk traffic |
| Process CPU/memory/lifecycle | Times/memory/limited process queries; D/P | proc/PID, pidfd where appropriate | Protected processes/cross-user details unavailable; PID reuse |
| OS/driver events and versions | Event Log, SetupAPI/WMI for infrequent inventory; D/P | journal/sysfs/udev | Channel ACLs/provider IDs differ; no universal reset event |
| GPU engine/VRAM | Windows GPU counters; P/U | DRM/sysfs/vendor APIs | Driver/engine support; do not sum engines blindly as total utilization |
| Temperature/clocks/power/throttling | Supported GPU SDKs where licensed; P/U | hwmon/vendor APIs | Hardware/driver/vendor dependent; CPU sensors not universal |
| DPC/ISR/scheduler detail | Narrow ETW/WPR-style tracing; P | perf/tracepoints/eBPF; E | Usually elevated/policy dependent, bounded opt-in; not baseline |
| Frame timings | External PresentMon adapter; D/P/U | Separate capture research; E/U | PresentMon is Windows; no assumed Linux equivalent or anti-cheat guarantee |
| Packet drop reasons / stack paths | Pktmon; D/P, deferred | optional tracing/eBPF/capture; E | Advanced diagnostic approval; potentially sensitive and high overhead |
| Game detection / manual marker | User allowlist/process lifecycle; RegisterHotKey; P | process registry and desktop-dependent shortcuts | No game-memory reads; global shortcut may be unavailable/conflict |

Primary API sources: [adapter discovery](https://learn.microsoft.com/en-us/windows/win32/api/iphlpapi/nf-iphlpapi-getadaptersaddresses), [route selection](https://learn.microsoft.com/en-us/windows/win32/api/netioapi/nf-netioapi-getbestroute2), [ICMP](https://learn.microsoft.com/en-us/windows/win32/api/icmpapi/nf-icmpapi-icmpsendecho2ex), [counter guidance](https://learn.microsoft.com/en-us/windows/win32/perfctrs/about-performance-counters), [Native Wi-Fi permissions](https://learn.microsoft.com/en-us/windows/win32/nativewifi/native-wifi-api-permissions), [Wi-Fi/location changes](https://learn.microsoft.com/en-us/windows/win32/nativewifi/wi-fi-access-location-changes), [ETW rights](https://learn.microsoft.com/en-us/windows/win32/api/evntrace/nf-evntrace-starttracew), [Pktmon](https://learn.microsoft.com/en-us/windows-server/networking/technologies/pktmon/pktmon), [PresentMon](https://github.com/GameTechDev/PresentMon), [Linux interface statistics](https://docs.kernel.org/networking/statistics.html), [Linux PSI](https://docs.kernel.org/accounting/psi.html).

Use low-frequency inventory and event subscriptions, not repeated shell commands. Microsoft advises performance counters are not for collection more than once per second; higher-resolution investigations need suitable direct APIs/tracing. No universal high-frequency PDH mode is proposed.

## Candidate causes, evidence, and limits

These are engineering hypotheses and maximum defensible interpretations, not published detection guarantees. Access follows the sources above.

| Candidate cause/domain | Required observations and support | Counterevidence / ambiguity | Defensible result / next test |
| --- | --- | --- | --- |
| PC/access link/router problem | Gateway and independent external anomalies on same path with good timing | Router deprioritizes echo; local scheduling delays; VPN mismatches | Local-path suspicion, usually weak/moderate; compare consenting second LAN observer or wired path |
| Upstream connectivity | Gateway usable, ≥2 independent external targets abnormal, same epoch | Targets filter echo, shared route/provider, router forwards poorly | Upstream-path suspicion; alternate method/target, router/ISP evidence; cannot name ISP as confirmed |
| Network adapter link interruption | Native link transition correlated with interface outage | User cable/adapter action, power transition, OS event delay | Confirm observed link transition; cause remains tentative; inspect event/device/cable context |
| Driver reset/instability | Validated provider reset event for affected adapter plus interruption | Reset may be consequence, event coverage missing, common DLL/driver names | Strong involvement if repeated/direct event; not proof driver defect; manual driver/cable comparison |
| Weak Wi-Fi / roaming | Valid signal/connectivity/roam events with timing and consent | Low signal can be healthy; AP load and RF interference unobserved | Conditional wireless association; compare Ethernet/AP location; cannot identify interference source |
| Bufferbloat / congestion | Latency rise during measured load with comparable idle baseline | Host pressure, remote server, traffic shaping, ICMP policy | Weak indication passively; explicit controlled load test needed, deferred pending approval |
| Background download/process | Process-attributed rates and repeated network degradation | Legitimate use, aggregate-only counters, independent upstream issue | Correlation; user pauses app and repeats; high utilization is not malware |
| VPN or virtual route effect | Route epoch/VPN state and repeated matched comparisons | Destination/server/time changes, policy routing unknown | Possible association, not “adapter conflict”; opt-in matched VPN-on/off test |
| DNS problem | Resolver error/latency versus direct endpoint reachability | Cached answers, captive portal, application-specific resolver | Confirm resolver test failure only; compare resolver/method with consent |
| ISP/transit/server problem | Multiple path/method observations, optionally independent endpoint evidence | Asymmetric routes, load balancing, common remote filtering | Inconclusive exact component; request server/router/second-host evidence |
| Game-specific network loss | Supported game/server loss statistics or cooperating endpoint | ICMP/TCP probes cannot represent arbitrary encrypted UDP game traffic | Unavailable without direct source; never convert ping loss into game loss |
| CPU/single-core contention | Per-core/process interval activity plus frame/scheduler evidence | High CPU expected; low-rate samples miss short stalls | Moderate association at most without intervention; matched workload retest |
| GPU/VRAM bottleneck | Valid GPU/frame duration/memory telemetry and workload context | Utilization/allocated VRAM alone insufficient; multiple engines | Conditional hypothesis; compare resolution/settings manually |
| Memory pressure/paging | Commit/available memory, faults, storage delays and affected frame intervals | Hard faults can be mapped-file reads, not RAM exhaustion | Pressure hypothesis; compare lower background memory use, no automatic pagefile changes |
| Storage contention | Disk service time/queue and attributable workload preceding responsiveness issues | 100% active time alone insufficient; unrelated workload | Correlation plus targeted pause/retest; cannot prove network packet loss |
| DPC/ISR/scheduling stall | Opt-in trace events, scheduler impairment and correlated symptoms | Standard probes only see app delays; trace loss/observer overhead | Observed trace contributor if valid, cause tentative; targeted reviewed trace |
| Thermal/power limiting | Direct supported limit/throttle flags, clocks and load | Temperature alone not proof, vendor thresholds differ | Unavailable when no supported source; user-controlled cooling/power verification |
| Game frame stutter / local freeze | Valid frame anomalies; separate network and scheduler quality | Presentation ≠ display/input latency; missing frames or disabled capture | Distinguish measured frame symptom from network evidence; multiple causes allowed |
| OS scheduling versus network | Due/dispatch delays, API RTT/completion and independent system evidence | No wire timestamps; host delay and real outage can coexist | Measurement impaired; do not assert physical loss absent direct evidence |

Detailed reset provider IDs, vendor sensor flags and process network attribution are intentionally not hardcoded in this proposal. Discover and validate per target version before using them as evidence. Missing telemetry weakens confidence; it never proves a component is healthy.
