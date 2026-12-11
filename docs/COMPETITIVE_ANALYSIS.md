# Competitive analysis

Desk research checked 2026-12-02 against publisher/project sources. Features and prices below are advertised, not independently validated. Taxes, promotions and regional differences may apply. No competitor was installed, instrumented, reverse-engineered or benchmarked. No resource-use comparison is verified; collect matched measurements later before making comparative performance claims.

| Product | Audience / documented depth and ease | OS relevant to this project | Price / licensing evidence | Implication for differentiation |
| --- | --- | --- | --- | --- |
| PingPlotter | Home/support/IT; route and latency timelines, history, multiple targets, troubleshooting assistance; approachable network focus | Windows desktop; Linux collection in Cloud listed | Free limited edition; Standard starts $6.99/mo, Pro $29/mo, Cloud $90/mo; perpetual options; proprietary | Existing automated assistance invalidates a blanket “first root-cause tool” claim; compare cross-domain evidence and offline workflow |
| Wireshark | Deep packet/protocol inspection for analysts; steep learning curve, payload/capture complexity | Windows and Linux | Free; GPL licensing; commercial use allowed but embedding/redistribution obligations need review | Excellent manual investigation reference; routine payload capture would conflict with product privacy/overhead goals |
| WinMTR | Simple combined ping/traceroute statistics for users/support | Windows | Free; project listing last updated 2013-04-15; exact code license not verified here | Useful baseline for network path symptoms; maintenance and interpretation limits argue against copying code blindly |
| LatencyMon | Windows latency/audio investigations; DPC/ISR/hard-fault contributors and reports for users/engineers | Windows | Free Home; paid Professional for commercial environment and added tests; exact purchase price not verified | Already explains some kernel latency problems; no basis to claim that driver analysis is novel |
| Intel PresentMon | Graphics frame-duration/latency collection and analysis, service/API/CLI; technical integration surface | Windows | Free source/core MIT; shipped third-party terms separate | Reuse an appropriate supported component through an adapter; avoid reinventing ETW frame interpretation |
| CapFrameX | Enthusiasts/reviewers; frame capture, comparison, sensor correlation, percentiles and reports | Windows target; exact supported build matrix not independently tested | Source available; composite LICENSE file needs per-component review, GitHub API returned NOASSERTION | Frame analysis and comparison already mature; unified network evidence and troubleshooting must add demonstrable value |
| MSI Afterburner | GPU monitoring/tuning, common gamer workflow; performance visualizations and hardware controls | Windows | Publisher markets free availability; redistribution/integration rights not established | Monitoring/tuning is familiar; avoid tuning/overlay scope and do not bundle without rights |
| HWiNFO | Detailed hardware/sensor inventory and logging for enthusiasts/professionals | Windows 64/ARM64 versions listed | Personal noncommercial use free; commercial use requires appropriate Engineer/Corporate terms; shared-memory limits differ | Sensor coverage is valuable but is not a free unrestricted SDK; no MVP runtime dependency |
| Windows Performance Analyzer | Deep ETW graph/table investigation for engineers; expert workflow | Windows | Distributed in Windows ADK; separate redistribution/support terms need checking | Powerful reference for manual validation; product opportunity is reduced investigation effort and understandable evidence |
| Latence | Gamer PC/network/FPS checks and before/after measurements, Windows optimization and profiles; account required | Windows 10/11 advertised | Free diagnostic tier; Pro €9/mo, founder €29/year or €49 lifetime advertised; proprietary | Direct overlap with combined network/gaming positioning; automatic tuning differs from this product's diagnosis-only policy |

Sources per row:

- [PingPlotter product/price comparison](https://www.pingplotter.com/products/). The table advertises an automated troubleshooting assistant; feature availability varies by edition. No claim of exclusive diagnostic capability is supportable.
- [Wireshark FAQ and commercial-use discussion](https://www.wireshark.org/faq.html).
- [WinMTR project listing](https://sourceforge.net/projects/winmtr/). Publisher age does not establish that a binary is unsafe or incompatible; it does require additional review before adoption.
- [LatencyMon publisher](https://www.resplendence.com/latencymon), [Professional features and commercial-use license](https://www.resplendence.com/latencymon_pro).
- [PresentMon project/components](https://github.com/GameTechDev/PresentMon), [core license](https://github.com/GameTechDev/PresentMon/blob/main/LICENSE.txt).
- [CapFrameX features](https://www.capframex.com/features), [composite license](https://github.com/CXWorld/CapFrameX/blob/master/LICENSE). Do not infer a whole-project MIT grant from one embedded component's license.
- [MSI Afterburner official page](https://www.msi.com/Landing/afterburner/graphics-cards).
- [HWiNFO licensing and usage limits](https://www.hwinfo.com/licenses/).
- [Microsoft WPA overview](https://learn.microsoft.com/en-us/windows-hardware/test/wpt/windows-performance-analyzer).
- [Latence current English product/pricing page](https://latence.app/en/). Performance numbers there are vendor examples; they are not evidence for our product.

## Opportunity and unresolved questions

Owner-selected positioning, 2026-12-10: a local internet reliability diagnostic workflow for individuals whose work or critical activities depend on a dependable connection, with professional esports players as a specialist segment. Connect network symptoms, host measurement impairment and resource/driver evidence, adding frame symptoms only where supported for esports. Recommend a targeted test, revisit the result, and provide redacted incident reports for ISP/support escalation. Surface data quality, conflicting evidence, missing capabilities, and multiple possible causes. Make the basic workflow useful without sign-in, game telemetry or system modifications. This updates our product hypothesis, not the dated competitor facts above.

This desk review does not prove competitors lack those features, establish willingness to pay, or validate diagnostic accuracy. Test representative workflows: an intermittent connection symptom during important work; delayed probe scheduling during a freeze; gateway echo filtering without user-visible network trouble; a missing collection window; simultaneous host and upstream problems; and storage activity coincident with esports frame stutter. Record whether each tool reaches a useful next test, its evidence transparency, report clarity, effort, observer overhead, and false accusations. Validate the reliability-user and professional-esports segments separately; do not promise zero loss or select subscriptions without recurring-value evidence.

Use external tools as comparison references only under their licenses. Do not copy proprietary implementations, redistribute freeware, or assume open source removes notice/reciprocity obligations. Pricing and licensing must be rechecked at adoption/release.
