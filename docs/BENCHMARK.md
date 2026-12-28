# boop Benchmark

Measurements of `boop.exe` version 0.1.0 from the GitHub Actions build, taken on December 28, 2026.

## Test machine

| Component | Specification |
|---|---|
| Operating system | Windows 10 (build 19045) 64-bit |
| CPU | Intel Core i5-12500H, 16 threads |
| RAM | 16 GB |
| GPU | Intel Iris Xe and NVIDIA GeForce RTX 3050 Laptop |
| Display | 1920×1080 |
| Microphone | SteelSeries Sonar Microphone |

## Results

The overlay was 320 px and the settings window was closed. Each scenario was measured for 15 seconds.

| Scenario | CPU (% of one core) | CPU (% of total) | RAM (working set) | Private RAM |
|---|---:|---:|---:|---:|
| Idle, microphone off | 0.15% | 0.010% | 16.6 MB | 4.6 MB |
| Microphone on | 0.52% | 0.033% | 17.0 MB | 4.7 MB |
| Typing animation | 0.49% | 0.030% | 14.5 MB | 4.4 MB |
| Talking animation | 0.42% | 0.026% | 14.5 MB | 4.5 MB |
| Sleeping | 0.09% | 0.005% | 14.5 MB | 4.4 MB |

CPU usage was calculated from process cycle counts. With the settings window open, RAM usage rises to about 26 MB.

## Functional tests

| Test | Result |
|---|---|
| Overlay renders transparently over the desktop | Pass |
| Window title is `boop — by FJ_Dev` | Pass |
| Settings window opens and closes, and every tab renders | Pass |
| Overlay, click-through, and animation cycle hotkeys | Pass |
| Hand reacts to the keyboard | Pass |
| Hand and mouse react to pointer movement | Pass |
| Microphone is detected and the mouth follows the sound level | Pass |
| Character falls asleep after inactivity | Pass |
| Overlay is registered as an app window for capture | Pass |

## Not yet tested

- Direct capture inside TikTok Studio Rust. If the overlay background is captured as black, use a chroma **Backdrop** in the Overlay tab.
- Running alongside games and during live streams.
- Multi-monitor setups.
- Unplugging a physical microphone while the app is running.

---

[Back to README](../README.md)
