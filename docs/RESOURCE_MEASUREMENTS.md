# Resource measurements

Experiment v1, 2026-12-05; extended v2, 2026-12-06. These are bounded offline size/boundary checks on one Windows development machine, not monitoring-overhead, cold-cache, game-impact or soak acceptance results. No external probes, real user database/backup, pruning, system changes, installations or host fault injection were used. Raw generated data and per-process measurements remain outside Git/OneDrive; only synthetic fixture definitions and aggregate findings are committed.

The [short loopback recorder experiment](#short-loopback-recorder-experiment) measures a separate, active workload.

## Reproduction and bounds

Use the existing approved isolated toolchain and external output directory:

```powershell
.\tools\dev.ps1 -CargoArgs @('build','--release','--locked','-p','diagnostic-storage','--example','resource_fixture')
.\tools\dev.ps1 -CargoArgs @('build','--release','--locked','-p','network-diagnostic')
$release = Join-Path $env:LOCALAPPDATA 'NetworkDiagnosticDev\target\release'
python -B tools/resource_probe.py --cli "$release\network-diagnostic.exe" --fixture "$release\examples\resource_fixture.exe"
# Small harness smoke only:
python -B tools/resource_probe.py --cli "$release\network-diagnostic.exe" --fixture "$release\examples\resource_fixture.exe" --quick
python -B -m unittest discover -s tools/tests -p test_resource_probe.py
```

The Windows-only runner exclusively allocates a fresh directory under `%LOCALAPPDATA%\NetworkDiagnosticDev\resource-probes`, rejects source/OneDrive destinations and requires at least 2 GiB free space. It uses a 512 MiB checked artifact budget, 60-second per-child watchdog and 8 MiB checked output limit. These are cooperative checks, not kernel-enforced quotas or guarantees against blocked process creation/I/O. Runs are explicit; repeated runs retain additional directories. No automatic recursive cleanup or monitoring schedule is installed. Do not invoke the low-level fixture example against a real diagnostic directory; it refuses an existing output directory and caps rows at 131,072.

The fixture example uses the public Store API to create one four-target Synthetic session, write batches of at most 256 observations and a complete session-end event, checkpoint/close SQLite and publish a redacted JSON export. Reserved documentation addresses are synthetic configuration only; the generator cannot send probes. Two ordinary unmarked standalone copies are created per size and inspected as legacy copies; no backup marker/authenticity is forged and none is pruned.

The size series measures three separate CLI processes per size/command: `storage check`, `replay` and `storage backups list`. It checks replay provenance/counts/coverage, typed check/inventory outcomes and SHA256 preservation of every generated input/copy. Valid trailing JSON whitespace pads the largest recording to exactly 64 MiB; three replays must succeed. One 64 MiB + 1-byte file must produce the fixed limit error. Both boundary inputs remain unchanged and replay creates no runtime directory. V1 has 34 checked child results including three fixture-generation processes. V2 adds a streaming dense recording generator and three dense replay processes for 38 checked results; generation timings are separate from read-command findings.

## Stored-session inspection

Harness v3 adds three `storage check-session` processes at each existing size. Each requires a successful structured result with four targets, the fixture's observation and event counts, and a complete terminal window. All 47 contracts passed on the Windows development machine. Source hashes and absent replay runtimes were preserved. The exact 64 MiB replay succeeded, the first excess byte was rejected, and the 4,096-group replay stayed within the existing output limit. The run retained 403,507,848 bytes of synthetic artifacts and reported zero native counter errors.

| Observations | Observed inspection wall time | Highest observed OS peak commit |
| --- | --- | --- |
| 1,024 | 49–71 ms | 2.35 MiB |
| 16,384 | 110–141 ms | 15.89 MiB |
| 131,072 | 601–657 ms | 99.41 MiB |

These are three fresh processes per size with warm-cache effects possible. The largest snapshot exercised serialization plus strict validation of the original stored fields. It leaves concurrent-writer behavior, other recording shapes and monitoring overhead open.

## Measurement semantics

Wall duration uses Python's monotonic performance counter around process launch, monitoring and final queries, including process startup and observer overhead. CPU seconds use the child's kernel + user time; this is not a machine-capacity CPU percentage. Short measured CPU values include zero and 15.625 ms increments and cannot support precise sub-interval CPU comparisons. [Python subprocess semantics](https://docs.python.org/3/library/subprocess.html), [Windows GetProcessTimes](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-getprocesstimes).

The runner opens only its own child's query-only process handle, samples approximately every 10 ms and closes that handle after synchronous queries. Python Popen retains ownership of its separate process/wait handle. Memory fields distinguish the maximum observed OS lifetime-peak working-set/commit counters from maximum sampled current private bytes. These are not interchangeable: working set measures resident pages; commit/private bytes do not mean resident RAM. A last successful query may precede process completion, so observed peaks can be lower bounds; private sampling can miss brief peaks. Denied/missing counters are null with numeric error codes, never invented zeroes. No native messages, paths, process identifiers, host identifiers or environment are copied into the report. [GetProcessMemoryInfo](https://learn.microsoft.com/en-us/windows/win32/api/psapi/nf-psapi-getprocessmemoryinfo), [PROCESS_MEMORY_COUNTERS_EX definitions](https://learn.microsoft.com/en-us/windows/win32/api/psapi/ns-psapi-process_memory_counters_ex).

## V1 observed results

Final optimized release CLI SHA256: `b433b7457956d9c1ce338fc7502eea1cad5a747e8bfeeb11da48c9450704340e`. Fixture generator SHA256: `1ad7607ff76ac323a73353761c6ec25be44a475bdfb3a9dc41aac9bfa2fd3174`. Final series ran at UTC anchors 2026-12-05 22:01:04–22:01:13. All 34 command contracts passed, all inspected copies/checks passed, all input hashes matched, and no counter read reported a native error. The table excludes generation and gives observed ranges over three fresh processes; caches were not flushed and test order was not randomized.

| Observations | SQLite bytes | JSON bytes | Check wall ms | Replay wall ms | Two-copy inventory wall ms |
| --- | --- | --- | --- | --- | --- |
| 1,024 | 475,136 | 285,956 | 37–260 | 38–41 | 37–41 |
| 16,384 | 7,028,736 | 4,644,745 | 49–51 | 49–76 | 59–72 |
| 131,072 | 56,090,624 | 37,643,498 | 167–177 | 218–225 | 285–309 |

Largest ordinary replay: maximum observed OS peak working set 70.44 MiB, peak commit 98.11 MiB, sampled private 98.06 MiB and CPU 187.5–203.125 ms. Largest main checks: working set 8.80 MiB, peak commit 3.31 MiB and CPU 140.625 ms. Two largest-copy inventories: working set 8.83 MiB, peak commit 3.55 MiB and CPU 250–281.25 ms. The small-case 259 ms outlier is retained; background development/scheduling and observer effects were not isolated.

The byte-boundary experiment found speculative whole-file input-buffer growth. Before correction, the exact 64 MiB valid replay reached observed peak commit 194.30 MiB, sampled private 194.24 MiB and working set 134.41 MiB. The 64 MiB + 1 rejection had similar allocation. Moving only the overflow byte did not change that observation. The final reader uses fixed-size reads, fallible capped geometric input-buffer reservation and a separate one-byte overflow sentinel, avoiding the whole-file reader's speculative EOF growth. Its exact-limit replay reached peak commit 98.08 MiB, sampled private 98.06 MiB and working set 88.57 MiB over three runs (251–276 ms wall; 218.75–250 ms CPU). The over-limit rejection reached peak commit 98.04 MiB and working set 70.43 MiB in one 93 ms process. This is an observed allocation improvement, not a generalized speedup. [Rust Read semantics](https://doc.rust-lang.org/std/io/trait.Read.html), [fallible exact Vec reservation and allocator limits](https://doc.rust-lang.org/std/vec/struct.Vec.html#method.try_reserve_exact).

Accepted formats, 64 MiB input/one-extra-byte consumption and privacy remain unchanged. Input reservation failure now has a fixed explicit error. The new regression covers power-of-two/non-power-of-two buffer capacities on tested allocators, exact-limit valid input, one-byte overflow without consuming its tail, interrupted sentinel reads and private I/O-error suppression. Existing fragmented-reader/mutation/strict-contract tests remain necessary; total process memory can exceed the input cap because typed records, parsing, allocator transients and analysis also allocate.

## Limits and next evidence

No maximum-memory guarantee or monitoring <100 MiB acceptance claim follows from these experiments. The proposed monitoring resource targets in [validation](VALIDATION.md) are separate from explicit offline replay. V1 covers one simple four-path shape; v2 adds the chosen maximum-group/event fixture below. Both measure only two backups per size and about 53.5 MiB per database. This does not establish behavior for 512 MiB databases, 64 inspected copies, all path/event/payload combinations, active WAL writers or unfamiliar filesystems. CPU/wall precision, warm caches, process-launch overhead and sampling bound interpretation. Hardware/software variability, observer overhead, cold-cache/randomized comparisons and full resource/24-hour soak acceptance remain open.

Next: review coverage-guided fuzz targets/tooling and environment/license requirements before any installation. Native multi-adapter/VPN/ACL/cancellation, actual disk-full/power-loss and full restoration remain separate controlled gates. Longer external probing, new tools or disruptive lab work still require their existing approvals.

## V2 maximum-group/event shape

The 2026-12-16 release rerun after adding stored observation validation passed all 38 synthetic contracts. It accepted the exact 64 MiB replay input, rejected the first excess byte and processed the 4,096-group dense report within the harness output limit. Input hashes matched, the dense runtime directory stayed absent, and the run retained 403,501,938 bytes outside the source tree.

A separate release check copied the 131,072-row fixture into a temporary synthetic runtime and gave each observation a 256-byte synthetic reason. The verified redacted export wrote 37,643,481 bytes and replayed all rows. Explicit sensitive verified export hit the 64 MiB limit, returned an error and left neither a destination nor a temporary export file. The source database hash matched after both attempts.

The fixed `dense_paths_events_v1` fixture is shared by portable integration tests and the explicit release fixture generator in `tools/recording_shape.rs`. It streams 16,384 observations over four targets, 4,096 target/clock/route groups and four clock segments. Each group has three replies (10/20/30 ms), one timeout and one scheduling-impaired reply. There are exactly 65,536 typed events: four clock anchors, 4,096 route events, 61,435 redacted markers and one session end. Headers/anchor reasons contain a named synthetic privacy canary; reports must omit it. Dense mode creates only JSON, independently of the separate Store-generated database size fixtures.

Two portable tests verify exact-limit acceptance, expected raw/filtered counts/means/timeout rates, no jitter bridge across filtered/timeout/path gaps, source-text privacy and observation-order invariance. Three negative cases add one group, add one event, and regress event ordering. They must reject with bounded errors. These chosen boundary cases are not coverage-guided fuzzing or proof that all accepted payload combinations are safe.

The full v2 release run used CLI SHA256 `f9950f74a598593a4f238d9a87ddb977e3e7c68e973f98228fe249872c0a5dd1` and fixture SHA256 `9d947188309d5cfde4a14df0dbe4d9d216ed99b7742b94dd40f6c8a5abdb145b`, with UTC anchors 2026-12-06 21:59:13–21:59:21. All 38 contracts passed with no counter errors; input hashes matched and boundary/dense replay runtime directories stayed absent. The dense JSON is 10,531,428 bytes. Over three fresh CLI processes it took 80–95 ms wall and 62.5 ms reported CPU, with maximum observed OS peak working set 23.19 MiB, peak commit 25.98 MiB and maximum sampled private bytes 24.15 MiB (8–9 samples/process). Artifacts total 391,165,458 bytes. Sampling, counter precision, warm-cache/order and observer limitations above apply; this is not a general memory or speed guarantee.

## Borrowed replay event payloads

Two release runs per build and input used baseline, candidate, candidate, baseline order with the existing 10 ms process sampler. All three inputs shared 16,384 observations and 65,536 events. The extended event input replaced generic markers with valid notifications carrying a 128-byte synthetic label. The boundary input reached exactly 64 MiB with trailing JSON whitespace. All twelve reports were byte-identical. Input hashes and the absent runtime directory were preserved.

| Synthetic input | Bytes | Peak commit MiB, baseline / candidate | Sampled private MiB, baseline / candidate |
| --- | ---: | --- | --- |
| Dense | 10,531,428 | 25.91–25.98 / 25.87–25.90 | 23.37–23.64 / 22.52–22.55 |
| Extended event text | 18,395,108 | 49.95–49.96 / 49.95–49.98 | 41.21–49.94 / 38.59–38.61 |
| Exact input boundary | 67,108,864 | 98.04 / 98.04–98.05 | 72.77–98.03 / 97.99–98.04 |

Borrowing removes individual raw payload copies and retains the input buffer through validation. Sampled private memory fell for the first two inputs. Peak commit was close across builds, and the padded input varied across samples. A general peak memory or CPU improvement remains unverified. [Serde JSON borrowed raw values](https://docs.rs/serde_json/latest/serde_json/value/struct.RawValue.html).

## Reuse of unimpaired group statistics

On the Windows development host, matched release processes replayed three 131,072-observation fixtures in baseline, candidate, candidate, baseline order. The inputs used repeated RTT values, the same RTT values with every fifth row flagged, and varied RTTs with no flags. Each build produced identical reports for a given input. Local summary output from the same synthetic database was also byte-identical. The input files, database bytes and absent replay runtime directory were preserved.

| Input | CPU ms, baseline / candidate |
| --- | --- |
| Repeated RTT values, zero flags | 172–188 / 156 |
| Repeated RTT values, mixed flags | 281–313 / 313 |
| Varied RTT values, zero flags | 375–406 / 344–359 |

The candidate reuses the completed raw summary when no observations are flagged. It sorts the RTT values in place with the same total value order. The two unflagged inputs used less measured process CPU in these runs. The mixed-flag measurements overlapped, and wall time varied across runs. [Rust in-place slice sort](https://doc.rust-lang.org/std/primitive.slice.html#method.sort_unstable_by).

## Buffered replay output comparison

On 2026-12-14 the dense fixture was replayed by two isolated release CLI binaries, with four fresh processes per binary in baseline, buffered, buffered, baseline, buffered, baseline, baseline, buffered order. Both builds included per-group observation windows. All eight runs produced the same 5,040,470 report bytes, passed the 4,096-group and 65,536-event checks, preserved the input hash and left the runtime directory absent. A separate run with a closed output pipe reported an I/O error and exited with status 1.

| Release output path | Wall ms | OS peak working set MiB | OS peak commit MiB |
| --- | ---: | ---: | ---: |
| Whole report string | 90.3–260.4 | 23.18–23.22 | 25.89–25.99 |
| Buffered writer | 91.0–288.2 | 23.14–23.20 | 25.95–25.98 |

The buffered writer removes the whole-document serialization allocation. These measurements show similar process peaks and do not establish a speed or whole-process memory improvement. Sampling used the existing Windows resource harness with 9–13 samples per process. The sample includes the first launch of each binary. Cache, launch, counter timing and observer limitations above apply.

A second eight-process comparison applied the same order to two buffered builds with different event lifetimes. The newer build releases event payloads during validation. Output again matched byte for byte and all replay contracts passed. Peak commit stayed within 25.91–25.98 MiB across both builds. The first decode still holds input bytes and typed wire records together.

## Offline latency spike analysis

On 2026-12-16, the full resource harness was repeated after adding paired timing, clock and route evidence. All 38 child contracts passed, including the exact 64 MiB input boundary and the dense 4,096-group report within the existing 8 MiB output guard. Input hashes stayed unchanged, and both boundary and dense replay left their runtime directories absent. The run retained 403,488,429 bytes of synthetic artifacts outside the repository.

On 2026-12-15 the Windows resource harness ran two fresh processes per release binary and shape in baseline, spike analysis, spike analysis, baseline order. The dense fixture has 4,096 groups. The 131,072-observation fixture has four longer paths with enough replies to warm the baseline. Existing report fields compared equal after the two new fields were removed. Expected eligible-reply and crossing counts matched, hashes of the input files stayed unchanged, no runtime directory appeared, and the counter reported no errors.

| Synthetic shape | Baseline wall ms | Spike analysis wall ms | Peak commit across both builds MiB |
| --- | ---: | ---: | ---: |
| Dense groups | 89.9–195.5 | 90.4–168.7 | 25.93–25.96 |
| Four long paths | 167.1–174.9 | 343.6–347.4 | 98.04–98.12 |

Dense output grew from 6,600,710 bytes to 7,280,697 bytes. The long fixture exercised a warmed detector, and its elapsed runtime increased in both measured runs. These offline measurements cover two synthetic inputs and a small run order on one Windows host.

A 2026-12-15 follow-up compared the same clustered report before and after reusing an unchanged threshold. Both 131,072-observation fixtures used four paths. One retained the original periodic RTT pattern and one replaced RTTs with values from 1 to 37 ms using a fixed seeded generator. Four processes per build and fixture ran in two opposite balanced orders. Outputs matched byte for byte within each fixture. The input hashes stayed unchanged, the runtime remained absent and the Windows counter reported no errors.

| Synthetic RTTs | Baseline CPU ms | Threshold reuse CPU ms | Peak commit across both builds MiB |
| --- | ---: | ---: | ---: |
| Periodic | 343.8–406.2 | 171.9–187.5 | 98.06–98.12 |
| Varied | 390.6–421.9 | 390.6–421.9 | 98.07–98.11 |

The periodic results exercise identical-value replacement. The varied comparison has overlapping results. These are offline fixture measurements on one Windows host.

## Short loopback recorder experiment

```powershell
.\tools\dev.ps1 -CargoArgs @('build','--release','--locked','-p','network-diagnostic')
$cli = Join-Path $env:LOCALAPPDATA 'NetworkDiagnosticDev\target\release\network-diagnostic.exe'
python -B tools/loopback_resource_probe.py --cli $cli
```

The opt-in experiment runs two fresh 30-second recordings at one probe per second per target, using IPv4 and IPv6 loopback only. The control waits for exit and queries total child CPU time. The second run also samples memory and handles at a nominal 250 ms interval. Both recordings use separate disposable runtimes outside source and OneDrive. They are exported with default redaction and verified with strict replay. Only aggregate results and binary provenance are printed. Each child has a 60-second watchdog and a checked output limit.

CPU as a share of logical capacity divides child user plus kernel time by wall seconds and logical processor count. The private-byte p95 excludes the first five seconds. Handle ranges cover seconds 5–10 and 25–30. The scheduling comparison reports recorded gaps, scheduling impairment and p95 elapsed time from scheduled slot to echo API dispatch among recorded invocations. Sub-second sampling can miss short peaks. Missing counter readings stay null and numeric errors are reported. [Windows process time](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-getprocesstimes), [Windows handle counts](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-getprocesshandlecount).

On 2026-12-14, Windows build 26300 ran the control first using release CLI SHA256 `b70a7c0362b433ef50e48ab683dbd43142affd131ed57880f061ecfccf495618`. Both recordings replayed with all 60 replies, zero missing slots and zero scheduling-impaired observations. P95 dispatch lateness was 18.24 ms in the control and 18.47 ms in the sampled run. The child used 0.021% and 0.024% of logical CPU capacity, respectively. Across 121 memory samples the maximum private bytes and post-warm-up p95 were both 2.23 MiB. Both handle ranges were 110–110 and counter queries reported no errors.

One fixed-order pair can surface obvious differences. It cannot isolate the sampler's effect from startup, caches or host activity. This loopback workload leaves external-path overhead, long-term growth and the 24-hour acceptance gate open.

### Compare both run orders

```powershell
python -B tools/loopback_resource_probe.py --cli $cli --counterbalanced
```

This option runs four 30-second recordings, ordered control, sampled, sampled, control. Each condition runs first in one pair and second in the other. All four recordings replay independently. The report retains the results and order of each pair and gives differences as sampled minus control. A missing CPU reading leaves its difference null. Dispatch p95 differences require all 60 echo API invocations in each recording. Missing due slots remain visible even when a dispatch difference is unavailable.

Reversing the order gives a check for a consistent difference across both positions. Two pairs can still reflect unrelated changes in background activity or other drift. The experiment estimates no confidence interval and sets no performance threshold. [NIST guidance on detecting run-order drift](https://www.itl.nist.gov/div898/handbook/pmd/section4/pmd443.htm).

The 2026-12-14 comparison used the same Windows build and release binary as the first pair. All four recordings replayed with 60 replies, zero gaps and zero scheduling-impaired observations. Neither sampled run reported a counter error.

| Pair order | Sampled minus control p95 dispatch delay | Sampled minus control CPU (percentage points) | Sampled private memory p95 | Sampled handles, early → late |
| --- | ---: | ---: | ---: | --- |
| Control, sampled | +1.06 ms | +0.0047 | 2.41 MiB | 107–111 → 113 |
| Sampled, control | −1.50 ms | −0.0047 | 2.35 MiB | 106 → 110 |

The dispatch and CPU differences changed sign between the two pairs. The late handle range was higher in both sampled runs. The experiment did not identify which handles changed or whether the counts would stabilize beyond 30 seconds.

### Three-minute handle-count check

```powershell
python -B tools/loopback_resource_probe.py --cli $cli --handle-trend
```

This option takes one 180-second recording at the same loopback probe rate and nominal 250 ms resource sampling interval. The monitor has a 210-second watchdog. The run uses a fresh disposable runtime and verifies the saved recording with strict replay.

The report includes the number of successful handle queries, the minimum and maximum count, and the last count in each elapsed-time window. Windows are measured from process launch and exclude their upper endpoints. An empty window leaves the range and last count null. The observed count covers all handles owned by the CLI process. It provides no handle-level attribution, and sampling can miss short-lived allocations. [Windows process handle count](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-getprocesshandlecount).

On 2026-12-14, the same release binary on Windows build 26300 saved and replayed 360 replies with zero gaps and zero scheduling-impaired observations. The process used 0.024% of logical CPU capacity, and sampled private memory was 2.47 MiB at p95 after warm-up. The handle windows contain 719 samples and the process counters reported no errors.

| Elapsed seconds | Samples | Handle range | Last count |
| --- | ---: | ---: | ---: |
| 0–5 | 20 | 3–108 | 108 |
| 5–10 | 20 | 108–110 | 110 |
| 10–30 | 80 | 110–117 | 110 |
| 30–60 | 120 | 110 | 110 |
| 60–90 | 119 | 110 | 110 |
| 90–120 | 120 | 110–120 | 110 |
| 120–150 | 120 | 108–112 | 112 |
| 150–180 | 120 | 112 | 112 |

The count was 110 throughout seconds 30–90. It reached an observed peak of 120 before returning to 110 and ended with 30 seconds at 112. This run shows periods of stability and a net increase of two handles from second 30 to the final window. The cause of those changes and stability over longer durations remain open.

A separate [collector handle audit](ROUTE_SHUTDOWN.md#windows-collector-handle-audit) found two two-handle steps after the first two echoes, in both IPv4-first and IPv6-first order. Later echoes held at the new count. The relationship to the recorder's later step and observed peak remains unverified.

### Scheduled wakeups

Two release runs per build used baseline, candidate, candidate, baseline order with 15-second IPv4 and IPv6 loopback sessions at one probe per second per target. The baseline used a 20 ms polling timer. The candidate woke for the next due probe, one-second health sample or stop deadline. All four runs replayed 30 replies and complete coverage.

| Measure | Baseline | Candidate |
| --- | --- | --- |
| Process CPU seconds | 0.0625, 0.1406 | 0.1094, 0.0938 |
| Dispatch lateness p95 ms | 13.17, 111.11 | 15.02, 11.02 |
| Scheduling impairment flags | 0, 2 | 0, 0 |

CPU readings overlapped. One baseline run had two impairment flags. The short local series leaves the cause of that run's extra dispatch lateness and the effect on long-run overhead unresolved.
