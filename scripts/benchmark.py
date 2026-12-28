"""Benchmark a boop executable on Windows and save the results as JSON.

Usage: python scripts/benchmark.py <exe> [--warmup 3] [--duration 15] [--out docs/benchmark.json]

Each scenario starts a fresh boop process with a controlled configuration.
%APPDATA%\\boop\\config.toml is backed up first and always restored afterwards.
The mouse scenario moves the pointer with synthetic input, so leave the mouse
alone while the benchmark runs.
"""
import argparse
import copy
import ctypes
import datetime
import json
import os
import platform
import re
import signal
import statistics
import subprocess
import sys
import threading
import time
from ctypes import wintypes as w
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
MIB = 1024 * 1024
CALIBRATION_RUNS = 5
CALIBRATION_SECONDS = 0.5
MEMORY_SAMPLE_SECONDS = 1.0

OVERLAY_CLASS = "boop_overlay"
SETTINGS_CLASS = "boop_settings"
INSTANCE_MUTEX = "Local\\boop_single_instance"
WM_CLOSE = 0x0010

# Field names and enum values follow src/config.rs, src/animation.rs,
# src/backdrop.rs and src/characters.rs. Keyboard, mouse, audio, hotkeys and
# update checks are off unless a scenario turns them on, and sleep is pushed
# out of reach so every idle measurement stays idle.
BASE = {
    "version": 1,
    "log_level": "info",
    "language": "en",
    "overlay": {
        "visible": True,
        "always_on_top": True,
        "click_through": False,
        "lock_position": True,
        "size": 320,
        "scale": 1.0,
        "opacity": 1.0,
        "capture_friendly": True,
        "backdrop": "transparent",
        "mic_indicator": True,
        "border": "none",
        "background": "none",
        "background_path": "",
        "background_dim": 0.15,
    },
    "character": {
        "breathing": True,
        "blinking": True,
        "animation_speed": 1.0,
        "idle_timeout_secs": 3600.0,
        "drowsy_secs": 15.0,
        "sleep_enabled": True,
        "animation_override": "auto",
        "pack": "fj",
        "skin": "original",
        "prop": "keyboard",
        "transitions": True,
        "intense_reactions": True,
        "idle_animations": True,
    },
    "input": {
        "keyboard_enabled": False,
        "mouse_enabled": False,
        "mouse_sensitivity": 1.0,
        "mouse_threshold": 6.0,
        "finger_clicks": True,
        "click_effects": True,
        "gamepad_enabled": False,
    },
    "hotkeys": {
        "enabled": False,
    },
    "audio": {
        "enabled": False,
        "muted": False,
        "device": "",
        "sensitivity": 4.0,
        "noise_gate": 0.08,
        "smoothing": 0.5,
        "mouth_speed": 0.6,
        "mouth_min": 1,
        "mouth_max": 3,
    },
    "performance": {
        "max_fps": 60,
        "idle_fps": 8,
        "power_saving": False,
    },
    "app": {
        "check_updates": False,
    },
}

# Only shipped features are measured. Driving and gamepad modes are locked
# behind EXTRA_MODES_ENABLED in src/animation.rs.
# Valid animation_override values: auto, sleep, talk_demo, typing_demo.
SCENARIOS = [
    {"id": "idle"},
    {"id": "typing", "config": {"character": {"animation_override": "typing_demo"}}},
    {"id": "mouse", "config": {"input": {"mouse_enabled": True}}, "input": "mouse"},
    {"id": "talking", "config": {"character": {"animation_override": "talk_demo"}}},
    {"id": "sleeping", "config": {"character": {"animation_override": "sleep"}}},
    # Capture stays on, but the gate is raised so room noise cannot start talking.
    {"id": "microphone", "config": {"audio": {"enabled": True, "sensitivity": 0.1, "noise_gate": 0.9}}},
    {"id": "character_skin", "config": {"character": {"pack": "marcus", "skin": "gold"}}},
    {"id": "background_border", "config": {"overlay": {"background": "aurora", "border": "classic"}}},
    {"id": "power_saving", "config": {"performance": {"power_saving": True}}},
    # src/main.rs opens the settings window at startup when given --settings.
    {"id": "settings", "args": ["--settings"], "settings": True},
]


class PMC(ctypes.Structure):
    """PROCESS_MEMORY_COUNTERS_EX."""
    _fields_ = [
        ("cb", w.DWORD),
        ("PageFaultCount", w.DWORD),
        ("PeakWorkingSetSize", ctypes.c_size_t),
        ("WorkingSetSize", ctypes.c_size_t),
        ("QuotaPeakPagedPoolUsage", ctypes.c_size_t),
        ("QuotaPagedPoolUsage", ctypes.c_size_t),
        ("QuotaPeakNonPagedPoolUsage", ctypes.c_size_t),
        ("QuotaNonPagedPoolUsage", ctypes.c_size_t),
        ("PagefileUsage", ctypes.c_size_t),
        ("PeakPagefileUsage", ctypes.c_size_t),
        ("PrivateUsage", ctypes.c_size_t),
    ]


class MEMORYSTATUSEX(ctypes.Structure):
    _fields_ = [("dwLength", w.DWORD), ("dwMemoryLoad", w.DWORD)] + [
        (name, ctypes.c_ulonglong) for name in (
            "ullTotalPhys", "ullAvailPhys", "ullTotalPageFile", "ullAvailPageFile",
            "ullTotalVirtual", "ullAvailVirtual", "ullAvailExtendedVirtual",
        )
    ]


class MOUSEINPUT(ctypes.Structure):
    _fields_ = [
        ("dx", w.LONG), ("dy", w.LONG), ("mouseData", w.DWORD),
        ("dwFlags", w.DWORD), ("time", w.DWORD), ("dwExtraInfo", ctypes.c_size_t),
    ]


class INPUTUNION(ctypes.Union):
    # MOUSEINPUT is the largest member of the INPUT union.
    _fields_ = [("mi", MOUSEINPUT)]


class INPUT(ctypes.Structure):
    _fields_ = [("type", w.DWORD), ("u", INPUTUNION)]


def bind(dll, name, restype, *argtypes):
    fn = getattr(dll, name)
    fn.restype = restype
    fn.argtypes = argtypes
    return fn


class Win32:
    def __init__(self):
        k = ctypes.WinDLL("kernel32", use_last_error=True)
        u = ctypes.WinDLL("user32", use_last_error=True)
        ptr = ctypes.POINTER
        self.OpenProcess = bind(k, "OpenProcess", w.HANDLE, w.DWORD, w.BOOL, w.DWORD)
        self.CloseHandle = bind(k, "CloseHandle", w.BOOL, w.HANDLE)
        self.OpenMutexW = bind(k, "OpenMutexW", w.HANDLE, w.DWORD, w.BOOL, w.LPCWSTR)
        self.GetCurrentThread = bind(k, "GetCurrentThread", w.HANDLE)
        self.GetThreadPriority = bind(k, "GetThreadPriority", ctypes.c_int, w.HANDLE)
        self.SetThreadPriority = bind(k, "SetThreadPriority", w.BOOL, w.HANDLE, ctypes.c_int)
        self.QueryProcessCycleTime = bind(k, "QueryProcessCycleTime", w.BOOL, w.HANDLE, ptr(ctypes.c_ulonglong))
        self.QueryThreadCycleTime = bind(k, "QueryThreadCycleTime", w.BOOL, w.HANDLE, ptr(ctypes.c_ulonglong))
        self.GetProcessMemoryInfo = bind(k, "K32GetProcessMemoryInfo", w.BOOL, w.HANDLE, ptr(PMC), w.DWORD)
        self.GlobalMemoryStatusEx = bind(k, "GlobalMemoryStatusEx", w.BOOL, ptr(MEMORYSTATUSEX))
        self.GetPhysicallyInstalledSystemMemory = bind(
            k, "GetPhysicallyInstalledSystemMemory", w.BOOL, ptr(ctypes.c_ulonglong))
        self.GetActiveProcessorCount = bind(k, "GetActiveProcessorCount", w.DWORD, w.WORD)
        self.FindWindowExW = bind(u, "FindWindowExW", w.HWND, w.HWND, w.HWND, w.LPCWSTR, w.LPCWSTR)
        self.GetWindowThreadProcessId = bind(u, "GetWindowThreadProcessId", w.DWORD, w.HWND, ptr(w.DWORD))
        self.PostMessageW = bind(u, "PostMessageW", w.BOOL, w.HWND, w.UINT, w.WPARAM, w.LPARAM)
        self.SendInput = bind(u, "SendInput", w.UINT, w.UINT, ptr(INPUT), ctypes.c_int)
        self.GetCursorPos = bind(u, "GetCursorPos", w.BOOL, ptr(w.POINT))
        self.SetCursorPos = bind(u, "SetCursorPos", w.BOOL, ctypes.c_int, ctypes.c_int)
        self.GetAsyncKeyState = bind(u, "GetAsyncKeyState", ctypes.c_short, ctypes.c_int)

    def find_window(self, cls, pid=None):
        hwnd = None
        while True:
            hwnd = self.FindWindowExW(None, hwnd, cls, None)
            if not hwnd:
                return None
            if pid is None:
                return hwnd
            owner = w.DWORD()
            self.GetWindowThreadProcessId(hwnd, ctypes.byref(owner))
            if owner.value == pid:
                return hwnd

    def already_running(self):
        handle = self.OpenMutexW(0x00100000, False, INSTANCE_MUTEX)  # SYNCHRONIZE
        if handle:
            self.CloseHandle(handle)
            return True
        if ctypes.get_last_error() == 5:  # ERROR_ACCESS_DENIED: exists, owned by another user
            return True
        return self.find_window(OVERLAY_CLASS) is not None

    def process_cycles(self, handle):
        c = ctypes.c_ulonglong()
        if not self.QueryProcessCycleTime(handle, ctypes.byref(c)):
            raise ctypes.WinError(ctypes.get_last_error())
        return c.value

    def thread_cycles(self):
        c = ctypes.c_ulonglong()
        if not self.QueryThreadCycleTime(self.GetCurrentThread(), ctypes.byref(c)):
            raise ctypes.WinError(ctypes.get_last_error())
        return c.value

    def memory(self, handle):
        m = PMC()
        m.cb = ctypes.sizeof(PMC)
        if not self.GetProcessMemoryInfo(handle, ctypes.byref(m), m.cb):
            raise ctypes.WinError(ctypes.get_last_error())
        return m.WorkingSetSize / MIB, m.PrivateUsage / MIB

    def move_mouse(self, dx, dy):
        event = INPUT(type=0)  # INPUT_MOUSE
        event.u.mi = MOUSEINPUT(dx=dx, dy=dy, dwFlags=0x0001)  # MOUSEEVENTF_MOVE
        return self.SendInput(1, ctypes.byref(event), ctypes.sizeof(INPUT)) == 1

    def mouse_button_down(self):
        return any(self.GetAsyncKeyState(vk) & 0x8000 for vk in (0x01, 0x02, 0x04))


def toml_value(v):
    if isinstance(v, bool):
        return "true" if v else "false"
    if isinstance(v, str):
        return '"' + v.replace("\\", "\\\\").replace('"', '\\"') + '"'
    return repr(v)


def to_toml(cfg):
    lines = [f"{key} = {toml_value(v)}" for key, v in cfg.items() if not isinstance(v, dict)]
    for section, values in cfg.items():
        if isinstance(values, dict):
            lines += ["", f"[{section}]"]
            lines += [f"{key} = {toml_value(v)}" for key, v in values.items()]
    return "\n".join(lines) + "\n"


def scenario_config(overrides):
    cfg = copy.deepcopy(BASE)
    for section, values in overrides.items():
        for key, value in values.items():
            if key not in cfg[section]:
                raise KeyError(f"unknown config field {section}.{key}")
            cfg[section][key] = value
    return to_toml(cfg)


def spin(win, seconds):
    c0, t0 = win.thread_cycles(), time.perf_counter()
    while time.perf_counter() - t0 < seconds:
        pass
    c1, t1 = win.thread_cycles(), time.perf_counter()
    return (c1 - c0) / (t1 - t0)


def calibrate(win):
    """Cycles per second of one busy core.

    Preemption can only lower a sample, so the highest of several runs is the
    best estimate of a fully busy core.
    """
    thread = win.GetCurrentThread()
    previous = win.GetThreadPriority(thread)
    win.SetThreadPriority(thread, 2)  # THREAD_PRIORITY_HIGHEST
    try:
        spin(win, 0.25)
        samples = [spin(win, CALIBRATION_SECONDS) for _ in range(CALIBRATION_RUNS)]
    finally:
        win.SetThreadPriority(thread, previous)
    best = max(samples)
    if best <= 0:
        raise RuntimeError("CPU calibration failed")
    return best, samples


class MouseDriver:
    """Sweep the pointer back and forth so boop sees continuous movement."""

    STEP = 8
    STEPS_PER_LEG = 25
    INTERVAL = 0.016

    def __init__(self, win):
        self.win = win
        self.stop_event = threading.Event()
        self.sent = 0
        self.thread = threading.Thread(target=self.run, daemon=True)
        self.origin = w.POINT()

    def run(self):
        i = 0
        while not self.stop_event.is_set():
            if not self.win.mouse_button_down():
                # Keep one direction for several frames so deltas do not cancel out.
                sign = 1 if (i // self.STEPS_PER_LEG) % 2 == 0 else -1
                if self.win.move_mouse(sign * self.STEP, sign * self.STEP // 2):
                    self.sent += 1
                i += 1
            self.stop_event.wait(self.INTERVAL)

    def start(self):
        self.win.GetCursorPos(ctypes.byref(self.origin))
        self.thread.start()

    def stop(self):
        self.stop_event.set()
        self.thread.join()
        self.win.SetCursorPos(self.origin.x, self.origin.y)


def ensure_alive(p):
    if p.poll() is not None:
        raise RuntimeError(f"boop exited early with code {p.returncode}")


def wait_for_window(win, p, cls, timeout=10.0):
    deadline = time.perf_counter() + timeout
    while time.perf_counter() < deadline:
        ensure_alive(p)
        hwnd = win.find_window(cls, p.pid)
        if hwnd:
            return hwnd
        time.sleep(0.05)
    raise RuntimeError(f"{cls} window did not appear")


def shutdown(win, p):
    if p.poll() is None:
        hwnd = win.find_window(OVERLAY_CLASS, p.pid)
        if hwnd and win.PostMessageW(hwnd, WM_CLOSE, 0, 0):
            try:
                p.wait(timeout=5)
            except subprocess.TimeoutExpired:
                pass
        if p.poll() is None:
            p.kill()
    p.wait()
    deadline = time.perf_counter() + 5
    while win.already_running() and time.perf_counter() < deadline:
        time.sleep(0.05)


def measure(win, exe, scenario, rate, threads, warmup, duration):
    p = subprocess.Popen([str(exe), *scenario.get("args", [])], cwd=str(exe.parent))
    handle = None
    driver = None
    try:
        wait_for_window(win, p, OVERLAY_CLASS)
        if scenario.get("settings"):
            wait_for_window(win, p, SETTINGS_CLASS)
        if scenario.get("input") == "mouse":
            driver = MouseDriver(win)
            driver.start()
        time.sleep(warmup)
        ensure_alive(p)
        # PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ
        handle = win.OpenProcess(0x1000 | 0x10, False, p.pid)
        if not handle:
            raise ctypes.WinError(ctypes.get_last_error())

        samples = []
        c0, t0 = win.process_cycles(handle), time.perf_counter()
        end = t0 + duration
        while True:
            remaining = end - time.perf_counter()
            if remaining <= 0:
                break
            time.sleep(min(MEMORY_SAMPLE_SECONDS, remaining))
            ensure_alive(p)
            samples.append(win.memory(handle))
        c1, t1 = win.process_cycles(handle), time.perf_counter()

        if scenario.get("settings") and not win.find_window(SETTINGS_CLASS, p.pid):
            raise RuntimeError("settings window closed during measurement")
        if driver and driver.sent == 0:
            raise RuntimeError("could not send synthetic mouse movement")

        core = (c1 - c0) / (t1 - t0) / rate * 100
        return {
            "cpu_core_pct": round(core, 4),
            "cpu_total_pct": round(core / threads, 5),
            "working_set_mb": round(statistics.median(s[0] for s in samples), 2),
            "private_mb": round(statistics.median(s[1] for s in samples), 2),
        }
    finally:
        try:
            if driver:
                driver.stop()
            if handle:
                win.CloseHandle(handle)
        finally:
            shutdown(win, p)


def read_version():
    text = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    package = text.split("[package]", 1)[1].split("\n[", 1)[0]
    match = re.search(r'^version\s*=\s*"([^"]+)"', package, re.M)
    if not match:
        raise RuntimeError("could not read version from Cargo.toml")
    return match.group(1)


def registry_value(path, name, default=""):
    import winreg
    try:
        with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, path) as key:
            return str(winreg.QueryValueEx(key, name)[0]).strip()
    except OSError:
        return default


def machine_info(win):
    nt = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"
    build = sys.getwindowsversion().build
    name = registry_value(nt, "ProductName", "Windows")
    if build >= 22000 and name.startswith("Windows 10"):
        name = name.replace("Windows 10", "Windows 11", 1)
    release = registry_value(nt, "DisplayVersion") or registry_value(nt, "ReleaseId")
    arch = platform.machine() or "unknown"
    os_name = " ".join(part for part in (name, release, f"(build {build}, {arch})") if part)

    cpu = registry_value(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0", "ProcessorNameString")
    cpu = " ".join((cpu or platform.processor() or "Unknown CPU").split())

    threads = win.GetActiveProcessorCount(0xFFFF) or os.cpu_count() or 1

    installed_kb = ctypes.c_ulonglong()
    if win.GetPhysicallyInstalledSystemMemory(ctypes.byref(installed_kb)) and installed_kb.value:
        ram_gb = installed_kb.value / (1024 * 1024)
    else:
        status = MEMORYSTATUSEX()
        status.dwLength = ctypes.sizeof(MEMORYSTATUSEX)
        if not win.GlobalMemoryStatusEx(ctypes.byref(status)):
            raise ctypes.WinError(ctypes.get_last_error())
        ram_gb = status.ullTotalPhys / (1024 ** 3)

    return {"os": os_name, "cpu": cpu, "threads": int(threads), "ram_gb": round(ram_gb, 1)}


def read_optional(path):
    return path.read_bytes() if path.exists() else None


def restore_file(path, data):
    if data is None:
        path.unlink(missing_ok=True)
    else:
        tmp = path.with_name(path.name + ".restore")
        tmp.write_bytes(data)
        os.replace(tmp, path)


class ConfigGuard:
    """Back up the user's config and put it back no matter how the run ends."""

    def __init__(self, directory):
        self.dir = directory
        self.cfg = directory / "config.toml"
        self.backup = directory / "config.toml.benchmark.bak"
        self.marker = directory / "config.toml.benchmark.none"
        self.side_files = [directory / "config.toml.bak", directory / "config.toml.tmp"]
        self.log = directory / "boop.log"

    def leftover(self):
        for path in (self.backup, self.marker):
            if path.exists():
                return path
        return None

    def __enter__(self):
        self.dir_existed = self.dir.exists()
        self.original = read_optional(self.cfg)
        self.side = {path: read_optional(path) for path in self.side_files}
        self.log_existed = self.log.exists()
        self.dir.mkdir(parents=True, exist_ok=True)
        if self.original is None:
            self.marker.write_text("No config.toml existed before the benchmark.\n", encoding="utf-8")
        else:
            restore_file(self.backup, self.original)
        return self

    def write(self, text):
        self.cfg.write_text(text, encoding="utf-8")
        self.log_offset = self.log.stat().st_size if self.log.exists() else 0

    def check_accepted(self):
        """Fail if boop rejected the scenario config and fell back to defaults."""
        invalid = read_optional(self.side_files[0]) != self.side[self.side_files[0]]
        if not invalid and self.log.exists():
            data = self.log.read_bytes()
            start = self.log_offset if len(data) >= self.log_offset else 0
            invalid = b"config invalid" in data[start:]
        if invalid:
            raise RuntimeError("boop rejected the benchmark config; check scripts/benchmark.py against src/config.rs")

    def __exit__(self, *exc):
        # Do not let a second Ctrl+C interrupt the restore.
        for name in ("SIGINT", "SIGTERM", "SIGBREAK"):
            if hasattr(signal, name):
                signal.signal(getattr(signal, name), signal.SIG_IGN)
        restore_file(self.cfg, self.original)
        for path, data in self.side.items():
            if read_optional(path) != data:
                restore_file(path, data)
        if not self.log_existed:
            self.log.unlink(missing_ok=True)
        self.backup.unlink(missing_ok=True)
        self.marker.unlink(missing_ok=True)
        if not self.dir_existed:
            try:
                self.dir.rmdir()
            except OSError:
                pass
        print(f"Restored {self.cfg}" if self.original is not None else f"Removed temporary {self.cfg}", flush=True)
        return False


def interrupt(signum, frame):
    raise KeyboardInterrupt


def write_json(path, data):
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_name(path.name + ".tmp")
    tmp.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8", newline="\n")
    os.replace(tmp, path)


def main():
    parser = argparse.ArgumentParser(description="Benchmark a boop executable on Windows.")
    parser.add_argument("exe", type=Path, help="path to boop.exe")
    parser.add_argument("--warmup", type=float, default=3.0, help="seconds to wait before measuring (default 3)")
    parser.add_argument("--duration", type=float, default=15.0, help="seconds measured per scenario (default 15)")
    parser.add_argument("--out", type=Path, default=ROOT / "docs" / "benchmark.json",
                        help="where to write the results (default docs/benchmark.json)")
    args = parser.parse_args()

    if os.name != "nt":
        parser.error("this benchmark only runs on Windows")
    exe = args.exe.resolve()
    if not exe.is_file():
        parser.error(f"executable not found: {exe}")
    if args.duration <= 0 or args.warmup < 0:
        parser.error("--duration must be positive and --warmup non-negative")
    appdata = os.environ.get("APPDATA")
    if not appdata:
        parser.error("APPDATA is not set")

    win = Win32()
    if win.already_running():
        parser.error("boop is already running; close it before benchmarking")
    guard = ConfigGuard(Path(appdata) / "boop")
    leftover = guard.leftover()
    if leftover:
        parser.error(f"found a leftover backup at {leftover}; restore or remove it first")

    version = read_version()
    machine = machine_info(win)
    size = exe.stat().st_size
    configs = [scenario_config(s.get("config", {})) for s in SCENARIOS]

    for name in ("SIGTERM", "SIGBREAK"):
        if hasattr(signal, name):
            signal.signal(getattr(signal, name), interrupt)

    print(f"Benchmarking boop {version} from {exe}", flush=True)
    print(f"{machine['cpu']}, {machine['threads']} threads, {machine['ram_gb']} GB RAM", flush=True)
    print("Leave the mouse and keyboard alone until the benchmark finishes.", flush=True)
    rate, samples = calibrate(win)

    results = []
    with guard:
        print(f"{'scenario':<20}{'CPU core %':>12}{'CPU total %':>13}{'WS MB':>9}{'Private MB':>12}", flush=True)
        for scenario, text in zip(SCENARIOS, configs):
            guard.write(text)
            values = measure(win, exe, scenario, rate, machine["threads"], args.warmup, args.duration)
            guard.check_accepted()
            results.append({
                "id": scenario["id"],
                **values,
                "config": scenario.get("config", {}),
                "args": scenario.get("args", []),
                "synthetic_input": scenario.get("input"),
            })
            print(f"{scenario['id']:<20}{values['cpu_core_pct']:>12.3f}{values['cpu_total_pct']:>13.4f}"
                  f"{values['working_set_mb']:>9.1f}{values['private_mb']:>12.1f}", flush=True)

    write_json(args.out, {
        "schema": 1,
        "version": version,
        "date": datetime.date.today().isoformat(),
        "executable": {"name": exe.name, "size_bytes": size, "size_mb": round(size / MIB, 2)},
        "machine": machine,
        "overlay_size": BASE["overlay"]["size"],
        "warmup_seconds": args.warmup,
        "duration_seconds": args.duration,
        "max_fps": BASE["performance"]["max_fps"],
        "idle_fps": BASE["performance"]["idle_fps"],
        "calibration": {
            "cycles_per_second": round(rate),
            "runs": CALIBRATION_RUNS,
            "samples": [round(s) for s in samples],
        },
        "scenarios": results,
    })
    print(f"Wrote {args.out}", flush=True)
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except KeyboardInterrupt:
        print("Benchmark cancelled.", file=sys.stderr)
        sys.exit(130)
