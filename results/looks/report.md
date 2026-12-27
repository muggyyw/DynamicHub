# Verification report

- Microsoft Windows Server 2025 Datacenter build 26100, AMD EPYC 7763 64-Core Processor                , 4 logical processors, 16 GB RAM (virtual machine)
- Display 1024x768; 2026-12-27T23:45:56

| Result | Check | Detail |
|---|---|---|
| PASS | Silent per-user installation | program 1.84 MB, setup 0.7 MB |
| PASS | Version information and signature state | Dynamic Hub 1.7.0; signature: NotSigned |
| PASS | First start shows the introduction |  |
| PASS | Introduction can be completed through UI Automation |  |
| PASS | The looks can be chosen in the settings | notch, notch_cover, bubbles, cover, classic |
| PASS | Look classic: every state | idle 150x30 at 437,8 |
| PASS | Look classic: at the top it hangs where it should | window 250x40 at 387,8 |
| PASS | Look classic: timer beside the music |  |
| PASS | Look classic: sides, anywhere and back | left 8,148; right 608,148; free 206,8; low 327,277; top 327,8 |
| PASS | Look notch: every state | idle 178x30 at 442,0 |
| PASS | Look notch: at the top it hangs where it should | window 278x34 at 392,0 |
| PASS | Look notch: timer beside the music |  |
| PASS | Look notch: sides, anywhere and back | left 0,134; right 616,134; free 206,8; low 327,277; top 313,0 |
| measured | Look notch, idle (15 s) | 0.000 % of one core, 0.000 % of all 4; working set 47.2 MB, private working set 11.7 MB, private bytes 17.2 MB; 15 threads, 413 handles, 25 GDI |
| PASS | Look notch_cover: every state | idle 178x30 at 442,0 |
| PASS | Look notch_cover: at the top it hangs where it should | window 278x34 at 392,0 |
| PASS | Look notch_cover: colours of the artwork, only while music shows | left 138,87,77, right 41,86,81 |
| PASS | Look notch_cover: timer beside the music |  |
| PASS | Look notch_cover: sides, anywhere and back | left 0,134; right 616,134; free 206,8; low 327,277; top 313,0 |
| measured | Look notch_cover, idle (15 s) | 0.000 % of one core, 0.000 % of all 4; working set 47.7 MB, private working set 12.2 MB, private bytes 16.8 MB; 16 threads, 415 handles, 25 GDI |
| PASS | Look bubbles: every state | idle 198x40 at 408,8 |
| PASS | Look bubbles: at the top it hangs where it should | window 298x40 at 358,8 |
| PASS | Look bubbles: timer beside the music |  |
| **FAIL** | Bubbles: each has its place, opens its panel, gaps let clicks through | control 'Volume' not found |
| **FAIL** | Look bubbles: sides, anywhere and back | control 'Show activity' not found |
| measured | Look bubbles, music playing (15 s) | 0.521 % of one core, 0.130 % of all 4; working set 57.5 MB, private working set 21.4 MB, private bytes 26.8 MB; 21 threads, 527 handles, 25 GDI |
| measured | Look bubbles, idle (15 s) | 0.104 % of one core, 0.026 % of all 4; working set 57.4 MB, private working set 21.4 MB, private bytes 26.7 MB; 16 threads, 526 handles, 25 GDI |
| PASS | Look cover: every state | idle 150x30 at 456,8 |
| PASS | Look cover: at the top it hangs where it should | window 250x40 at 406,8 |
| PASS | Look cover: colours of the artwork, only while music shows | left 124,90,82, right 46,84,79 |
| PASS | Look cover: timer beside the music |  |
| PASS | Look cover: sides, anywhere and back | left 8,148; right 608,148; free 206,8; low 327,277; top 327,8 |
| measured | Look cover, music playing (15 s) | 0.104 % of one core, 0.026 % of all 4; working set 47.2 MB, private working set 11.6 MB, private bytes 16.2 MB; 15 threads, 407 handles, 25 GDI |
| measured | Look cover, idle (15 s) | 0.000 % of one core, 0.000 % of all 4; working set 47.1 MB, private working set 11.6 MB, private bytes 16.2 MB; 15 threads, 410 handles, 25 GDI |
| PASS | Notification, light theme and high contrast in the new looks |  |
| PASS | Frame times of the notch and the bubbles | classic: 26 frames in 400 ms = 63 fps, display 64 Hz, draw avg 3.55 ms, max 5.25 ms / 31 frames in 481 ms = 62 fps, display 64 Hz, draw avg 1.68 ms, max 5.54 ms; notch: 26 frames in 400 ms = 62 fps, display 64 Hz, draw avg 3.35 ms, max 5.28 ms / 31 frames in 481 ms = 62 fps, display 64 Hz, draw avg 1.36 ms, max 5.37 ms; bubbles: 26 frames in 401 ms = 62 fps, display 64 Hz, draw avg 4.48 ms, max 5.91 ms / 30 frames in 464 ms = 62 fps, display 64 Hz, draw avg 1.49 ms, max 8.59 ms; cover: 26 frames in 401 ms = 62 fps, display 64 Hz, draw avg 4.13 ms, max 5.34 ms / 31 frames in 481 ms = 62 fps, display 64 Hz, draw avg 1.65 ms, max 5.64 ms |
| PASS | No growth after changing looks and opening 60 times | private 14.6 -> 16.4 MB, handles 322 -> 317, GDI 25 -> 25 |

2 failed.
