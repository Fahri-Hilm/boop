# boop Benchmark

While idle, boop 0.4.0 uses **0.23% of one CPU core** (0.015% of the whole processor) and **15.2 MB of RAM**. The busiest scenario measured was *Settings window open* at 9.44% of one core, and memory peaked at 26.4 MB in *Settings window open*. The app itself is a single 8.3 MB executable.

Measured on December 28, 2026 with a 320 px overlay on 12th Gen Intel(R) Core(TM) i5-12500H (16 threads, 16 GB RAM).
**[Explore the interactive benchmark](https://fahri-hilm.github.io/boop/#benchmark)** to switch metrics and compare against your own hardware.

<img src="images/benchmark.png" alt="Bar chart of boop CPU and memory use per scenario. Idle uses 0.23% of one CPU core and 15.2 MB of RAM; the busiest scenario, Settings window open, uses 9.44% of one core." width="100%">

## Results

| Scenario | What it does | CPU (% of one core) | CPU (% of total) | Working set | Private memory |
|---|---|---:|---:|---:|---:|
| **Idle** | The character breathes and blinks with nothing else happening. | 0.23% | 0.015% | 15.2 MB | 4.4 MB |
| **Typing** | The fingers keep pressing keys, as if you were typing nonstop. | 0.54% | 0.033% | 15.1 MB | 4.3 MB |
| **Moving the mouse** | The hand follows a pointer that keeps moving back and forth. | 0.93% | 0.058% | 15.2 MB | 4.5 MB |
| **Talking** | The mouth moves along with a simulated voice. | 0.50% | 0.032% | 15.3 MB | 4.5 MB |
| **Sleeping** | The character is asleep, as it would be after you step away. | 0.10% | 0.006% | 15.3 MB | 5.0 MB |
| **Idle with microphone on** | The microphone is listening while the character stays idle. | 0.40% | 0.025% | 15.5 MB | 4.6 MB |
| **Another character with a skin** | Marcus is shown idle with the Gold skin applied. | 0.14% | 0.009% | 15.3 MB | 4.4 MB |
| **Animated background and border** | The Aurora background moves behind the character inside the Classic border. | 1.06% | 0.067% | 16.2 MB | 5.4 MB |
| **Power saving idle** | Idle with power saving turned on, which lowers the frame rate. | 0.10% | 0.007% | 15.2 MB | 4.5 MB |
| **Settings window open** | The settings window is open on its dashboard next to the overlay. | 9.44% | 0.590% | 26.4 MB | 12.8 MB |

## What the numbers mean

- **% of one CPU core**: how much of a single processor thread boop uses. 100% would mean one thread is fully busy.
- **% of total CPU**: the same work spread across all 16 threads of the test machine. This is close to what Task Manager shows.
- **Working set**: the memory boop currently has loaded in RAM, including shared Windows libraries.
- **Private memory**: the memory reserved for boop alone, which no other program shares.

## Putting it in perspective

- Idle boop takes up **0.093%** of the RAM in a 16 GB computer and **0.19%** of an 8 GB one.
- About **67** idle copies of boop would fit in 1 GB of RAM.
- In each second, idle boop keeps one CPU core busy for about **2.3 milliseconds**.
- Over a full hour of idling, that adds up to about **8.4 seconds** of work on one CPU core.
- *Settings window open* uses about **40.5×** the CPU of idle, which is still 0.590% of the test machine's total CPU.
- Power saving reduced idle CPU use by **55%** in this run.
- The 8.3 MB executable occupies **0.0032%** of a 256 GB drive.

## Details

<details>
<summary><b>Methodology</b></summary>

### Test machine

| Component | Specification |
|---|---|
| Operating system | Windows 10 Pro 22H2 (build 19045, AMD64) |
| CPU | 12th Gen Intel(R) Core(TM) i5-12500H |
| Logical threads | 16 |
| RAM | 16 GB |
| boop version | 0.4.0 |
| Executable | `boop.exe` (8.3 MB, 8,688,640 bytes) |
| Date | December 28, 2026 |

### Procedure

- Each scenario starts a fresh boop process with a 320 px overlay.
- The process warms up for 2 seconds and is then measured for 10 seconds.
- CPU use comes from the process cycle counter (`QueryProcessCycleTime`). One fully busy core is calibrated by spinning a thread 5 times and keeping the highest rate.
- Total CPU use is the one-core figure divided by the 16 logical threads of the test machine.
- Memory is sampled once per second during the measurement, and the median is reported. MB means 1,048,576 bytes.
- Keyboard input, mouse input, the microphone, hotkeys and update checks are off unless a scenario enables them. The idle timeout is raised so the character does not fall asleep on its own.
- Frame rate limits are 60 FPS while active and 8 FPS while idle.
- Driving and gamepad modes are not measured because they are still in development.

### Scenario setup

| Scenario | Changes from the baseline |
|---|---|
| Idle | baseline configuration |
| Typing | `character.animation_override = typing_demo` |
| Moving the mouse | `input.mouse_enabled = true`, continuous synthetic mouse movement |
| Talking | `character.animation_override = talk_demo` |
| Sleeping | `character.animation_override = sleep` |
| Idle with microphone on | `audio.enabled = true`, `audio.sensitivity = 0.1`, `audio.noise_gate = 0.9` |
| Another character with a skin | `character.pack = marcus`, `character.skin = gold` |
| Animated background and border | `overlay.background = aurora`, `overlay.border = classic` |
| Power saving idle | `performance.power_saving = true` |
| Settings window open | launch flag `--settings` |

</details>

<details>
<summary><b>Functional tests</b></summary>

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

### Not yet tested

- Direct capture inside TikTok Studio Rust. If the overlay background is captured as black, use a chroma **Backdrop** in the Overlay tab.
- Running alongside games and during live streams.
- Multi-monitor setups.
- Unplugging a physical microphone while the app is running.

</details>

## Reproduce these results

On Windows with Python 3.10 or newer, close boop and run:

```powershell
python scripts/benchmark.py target\release\boop.exe --warmup 2 --duration 10 --out docs/benchmark.json
python scripts/build_benchmark.py
```

The benchmark temporarily replaces `%APPDATA%\boop\config.toml` and restores your original settings when it finishes. Leave the mouse and keyboard alone while it runs. Regenerating the report requires Pillow (`python -m pip install pillow`).

---

[Back to README](../README.md)
