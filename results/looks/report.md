# Verification report

- Microsoft Windows Server 2025 Datacenter build 26100, AMD EPYC 7763 64-Core Processor                , 4 logical processors, 16 GB RAM (virtual machine)
- Display 1024x768; 2026-12-27T23:28:20

| Result | Check | Detail |
|---|---|---|
| PASS | Silent per-user installation | program 1.84 MB, setup 0.7 MB |
| PASS | Version information and signature state | Dynamic Hub 1.7.0; signature: NotSigned |
| PASS | First start shows the introduction |  |
| PASS | Introduction can be completed through UI Automation |  |
| PASS | The looks can be chosen in the settings | notch, notch_cover, bubbles, cover, classic |
| PASS | Look classic: every state | idle 150x30 at 437,8 |
| **FAIL** | Look classic: at the top it hangs where it should | control '*Verification tone*' not found |
| PASS | Look classic: sides, anywhere and back | left 8,148; right 608,148; free 206,8; low 186,277; top 186,8 |
| PASS | Look notch: every state | idle 178x30 at 301,0 |
| **FAIL** | Look notch: at the top it hangs where it should | control '*Verification tone*' not found |
| PASS | Look notch: sides, anywhere and back | left 0,134; right 616,134; free 206,8; low 186,277; top 172,0 |
| measured | Look notch, idle (15 s) | 0.000 % of one core, 0.000 % of all 4; working set 48.2 MB, private working set 12.7 MB, private bytes 19.1 MB; 15 threads, 415 handles, 25 GDI |
| PASS | Look notch_cover: every state | idle 178x30 at 301,0 |
| **FAIL** | Look notch_cover: at the top it hangs where it should | control '*Verification tone*' not found |
| **FAIL** | Look notch_cover: colours of the artwork, only while music shows | control '*Verification tone*' not found |
| PASS | Look notch_cover: sides, anywhere and back | left 0,134; right 616,134; free 206,8; low 186,277; top 172,0 |
| measured | Look notch_cover, idle (15 s) | 0.000 % of one core, 0.000 % of all 4; working set 49.2 MB, private working set 13.8 MB, private bytes 18.6 MB; 16 threads, 412 handles, 25 GDI |
| PASS | Look bubbles: every state | idle 198x40 at 267,8 |
| PASS | Look bubbles: at the top it hangs where it should | window 346x40 at 217,8 |
| **FAIL** | Bubbles: each has its place, opens its panel, gaps let clicks through | control '*Timers*' not found |
| PASS | Look bubbles: sides, anywhere and back | left 8,167; right 608,167; free 206,46; low 308,315; top 308,8 |
| measured | Look bubbles, music playing (15 s) | 0.729 % of one core, 0.182 % of all 4; working set 53.5 MB, private working set 17.5 MB, private bytes 22.0 MB; 17 threads, 520 handles, 25 GDI |
| measured | Look bubbles, idle (15 s) | 0.521 % of one core, 0.130 % of all 4; working set 53.5 MB, private working set 17.6 MB, private bytes 22.2 MB; 17 threads, 524 handles, 25 GDI |
| PASS | Look cover: every state | idle 150x30 at 437,8 |
| **FAIL** | Look cover: at the top it hangs where it should | control '*Verification tone*' not found |
| **FAIL** | Look cover: colours of the artwork, only while music shows | control '*Verification tone*' not found |
| PASS | Look cover: sides, anywhere and back | left 8,148; right 608,148; free 206,8; low 186,277; top 186,8 |
| measured | Look cover, music playing (15 s) | 0.000 % of one core, 0.000 % of all 4; working set 48.9 MB, private working set 13.3 MB, private bytes 18.7 MB; 16 threads, 411 handles, 25 GDI |
| measured | Look cover, idle (15 s) | 0.000 % of one core, 0.000 % of all 4; working set 48.8 MB, private working set 13.3 MB, private bytes 18.8 MB; 16 threads, 413 handles, 25 GDI |
| PASS | Notification, light theme and high contrast in the new looks |  |
| PASS | Frame times of the notch and the bubbles | classic: 26 frames in 400 ms = 63 fps, display 64 Hz, draw avg 2.92 ms, max 4.50 ms / 31 frames in 479 ms = 63 fps, display 64 Hz, draw avg 1.17 ms, max 5.42 ms; notch: 26 frames in 398 ms = 63 fps, display 64 Hz, draw avg 3.72 ms, max 4.34 ms / 31 frames in 481 ms = 62 fps, display 64 Hz, draw avg 1.52 ms, max 5.88 ms; bubbles: 26 frames in 399 ms = 63 fps, display 64 Hz, draw avg 3.76 ms, max 5.19 ms / 30 frames in 465 ms = 62 fps, display 64 Hz, draw avg 1.60 ms, max 9.50 ms; cover: 26 frames in 399 ms = 63 fps, display 64 Hz, draw avg 3.07 ms, max 4.18 ms / 31 frames in 480 ms = 62 fps, display 64 Hz, draw avg 1.37 ms, max 5.45 ms |
| PASS | No growth after changing looks and opening 60 times | private 14.6 -> 15.6 MB, handles 322 -> 317, GDI 25 -> 25 |

7 failed.
