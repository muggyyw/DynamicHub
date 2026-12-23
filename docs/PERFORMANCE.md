# Performance

Measured by `tests/windows/verify.ps1` on 2026-12-23, commit 86fe084, release build, Windows
animations switched on. **One run on a virtual machine; not a laptop or gaming PC.**

Machine: GitHub `windows-latest`, Windows Server 2025 (build 26100), AMD EPYC 9V45, 2 logical
processors, 8 GB RAM, one virtual 1024x768 display at 64 Hz, no GPU.

| Situation | CPU (% of one core) | Private working set | Working set | Private bytes |
|---|---|---|---|---|
| Idle, clock visible (30 s) | 0.000 | 6.7 MB | 39.0 MB | 12.1 MB |
| Idle again after use (30 s) | 0.000 | 6.2 MB | 36.8 MB | 10.2 MB |
| Running timer on screen (10 s) | 0.156 | 5.3 MB | 33.4 MB | 7.9 MB |
| System panel open, sampling (10 s) | 0.625 | 19.3 MB | 64.8 MB | 26.2 MB |

| | |
|---|---|
| Process start to visible capsule, warm, 5 runs | 50, 79, 49, 81, 80 ms (polled every 30 ms) |
| Opening and closing the panel | 62-63 fps on the 64 Hz display, 26-31 frames per animation |
| Time to draw a frame | 1.0-2.3 ms on average, 6.8 ms at most |
| 150 panel cycles | private bytes 10.1 -> 10.2 MB, handles 361 -> 357, GDI objects 25 -> 25 |
| Size | program 1.58 MB, installer 0.63 MB |

## Against the targets

- **Idle CPU below 0.1 %: met.** 0.000 % means Windows accounted no processor time in 30 s;
  its clock counts in steps of about 16 ms, so the real value is below 0.05 %.
- **Idle memory below 30 MB: depends on the measure.** Memory used by this program alone
  is 6.7 MB. The total working set, 39.0 MB, is above the target: the difference is mostly
  Windows libraries (Direct2D, DirectWrite, UI Automation, media) shared with other programs.
- **Animation at the refresh rate: met on this machine.**

## Method

CPU is the difference in `TotalProcessorTime` over the period. Memory comes from the process
counters. Frame times are logged by the program itself with `--trace-frames`, off by default.

## Not measured

GPU use, power draw, integrated graphics, high-resolution or 120+ Hz displays, a cold start
after boot, the effect on games, and the level animation while real sound plays.

## Version 1.1.0

Same method and kind of machine, 2026-12-23.

| Situation (30 s) | CPU (% of one core) | Private working set |
|---|---|---|
| Clock, notifications of other apps off | 0.000 | 6.7 MB |
| Clock, notifications on (looks once a second) | 0.625 | 5.6 MB |
| System summary kept in the capsule (every 3 s), notifications on | 0.677 | 12.0 MB |
