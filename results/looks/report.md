# Verification report

- Microsoft Windows Server 2025 Datacenter build 26100, AMD EPYC 7763 64-Core Processor                , 4 logical processors, 16 GB RAM (virtual machine)
- Display 1024x768; 2026-12-28T16:28:31

| Result | Check | Detail |
|---|---|---|
| PASS | Silent per-user installation | program 1.84 MB, setup 0.7 MB |
| PASS | Version information and signature state | Dynamic Hub 1.7.0; signature: NotSigned |
| PASS | First start shows the introduction |  |
| PASS | Introduction can be completed through UI Automation |  |
| **FAIL** | en looks | Method invocation failed because [System.Object[]] does not contain a method named 'FromHandle'. |
| **FAIL** | en bubbles | Method invocation failed because [System.Object[]] does not contain a method named 'FromHandle'. |
| **FAIL** | en side | control 'Delete' not found |
| PASS | en notification |  |
| PASS | en system |  |
| PASS | en calendar |  |
| PASS | en settings | 522,186,1398,845 |
| **FAIL** | tr looks | Method invocation failed because [System.Object[]] does not contain a method named 'FromHandle'. |
| **FAIL** | tr bubbles | Method invocation failed because [System.Object[]] does not contain a method named 'FromHandle'. |
| **FAIL** | tr side | control 'Sil' not found |
| PASS | tr notification |  |
| PASS | tr system |  |
| PASS | tr calendar |  |
| PASS | tr settings | 522,186,1398,845 |

6 failed.
