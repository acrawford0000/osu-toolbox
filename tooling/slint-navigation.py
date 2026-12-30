"""Exercise native X buttons against only disposable --workflows windows.

Run python tooling/slint-navigation.py [binary [manager analyzer medal home viewer toolbox-viewer]].
With no case names, also check the general and standalone history sequences.
Add --gpu with viewer cases to require the native WGPU path.
Add --screenshots to retain private link screenshots in the temp directory.
"""
import ctypes as c
from ctypes import wintypes as w
from pathlib import Path
import subprocess
import sys

u = c.WinDLL("user32", use_last_error=True)
callback = c.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)


def find_window(pid):
    found = []

    @callback
    def collect(handle, _):
        process = w.DWORD()
        tid = u.GetWindowThreadProcessId(w.HWND(handle), c.byref(process))
        if pid == process.value and u.IsWindowVisible(w.HWND(handle)):
            title = c.create_unicode_buffer(128)
            u.GetWindowTextW(w.HWND(handle), title, len(title))
            if title.value in ("osu! Toolbox", "Score Explorer", "Replay Viewer"):
                found.append((w.HWND(handle), tid))
        return True

    u.EnumWindows(collect, 0)
    if len(found) != 1:
        raise RuntimeError(f"Expected one visible test window, got {len(found)}")
    return found[0]


def press(pid, forward):
    handle, _ = find_window(pid)
    button = 2 if forward else 1
    for message in (0x020B, 0x020C):  # WM_XBUTTONDOWN, WM_XBUTTONUP
        if not u.PostMessageW(handle, message, button << 16, 0):
            raise c.WinError(c.get_last_error())


# Logical coordinates on the fixed 1200x900 software-rendered fixture.
# Never send input to another application or to the foreground window.
LINKS = {
    "home": ("home", 140, 728),
    "manager": ("replay-manager", 1039, 783),
    "analyzer": ("playstyle-analyzer", 1114, 594),
    "medal": ("medal-browser", 716, 286),
}


def click(pid, x, y):
    handle, _ = find_window(pid)
    bounds = w.RECT()
    if not u.GetClientRect(handle, c.byref(bounds)):
        raise c.WinError(c.get_last_error())
    if (bounds.right, bounds.bottom) != (1200, 900):
        raise RuntimeError(f"Unexpected client size {bounds.right} x {bounds.bottom}")
    for message, flags in ((0x0200, 0), (0x0201, 1), (0x0202, 0)):
        if not u.PostMessageW(handle, message, flags, x | (y << 16)):
            raise c.WinError(c.get_last_error())


def test_link(binary, case, screenshots):
    name, x, y = LINKS[case]
    cmd = [binary, "--software", "--capture", "--size=1200x900", "--workflows",
           "--navigation-test", "--navigation-input", "--link-" + case]
    if screenshots:
        cmd.append("--link-screenshots")
    events = []
    with subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT) as process:
        for data in process.stdout:
            line = data.decode(errors="replace").strip()
            print(line, flush=True)
            if line == "Click " + name:
                events.append("click")
                click(process.pid, x, y)
            elif line == "Return " + name:
                events.append("return")
                x, y = (1096, 60) if case == "medal" else (116, 138)
                click(process.pid, x, y)
            elif line.startswith("Input "):
                forward = line.split()[-1] == "1"
                events.append("forward" if forward else "back")
                press(process.pid, forward)
        expected = ["click", "back", "forward"]
        if case != "home":
            expected.append("return")
        expected.append("back")
        if case != "home":
            expected.append("forward")
        if process.wait() or events != expected:
            raise RuntimeError(f"{name} cross-app navigation failed after {events}")


def viewer_pages(binary, standalone, gpu=False):
    cmd = [binary, "--software", "--capture", "--size=1200x900", "--workflows", "--viewer-pages"]
    if gpu:
        cmd.remove("--software")
    initialized = False
    if standalone:
        cmd.append("--replay-viewer")
    # The Toolbox rail also has a return-to-home row.
    dy = 0 if standalone else 42
    points = {"include": (278,184), "copy": (776,452), "filters": (582,190), "options": (562, 118), "mute": (604, 123), "volume": (484, 169), "close": (811, 58), "search": (88, 168 + dy), "windows": (88, 206 + dy), "add": (969, 42), "skin": (846, 205)}
    seen = []
    with subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT) as process:
        for data in process.stdout:
            line = data.decode(errors="replace").strip()
            print(line, flush=True)
            if line.startswith("WGPU ") and "rendering initialized" in line:
                initialized = True
            if line.startswith("Viewer click "):
                key = line.split()[-1]
                seen.append(key)
                click(process.pid, *points[key])
            elif line.startswith("Input "):
                forward = line.split()[-1] == "1"
                seen.append("forward" if forward else "back")
                press(process.pid, forward)
        if process.wait() or seen != ["options", "mute", "volume", "close", "search", "include", "copy", "filters", "windows", "back", "forward", "add", "skin"]:
            raise RuntimeError(f"Viewer page navigation failed after {seen}")
        if gpu and not initialized:
            raise RuntimeError("Requested WGPU viewer verification but WGPU did not initialize")


def run(binary, args):
    cmd = [binary, "--software", "--capture", "--size=640x510", "--workflows", "--navigation-test", "--navigation-input", *args]
    with subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT) as process:
        count = 0
        for data in process.stdout:
            line = data.decode(errors="replace").strip()
            print(line, flush=True)
            if line.startswith("Input "):
                press(process.pid, line.split()[-1] == "1")
                count += 1
        if process.wait() or count != (9 if args else 15):
            raise RuntimeError(f"Native navigation failed after {count} inputs")


if __name__ == "__main__":
    exe = Path(sys.argv[1] if len(sys.argv) > 1 else "target/debug/toolbox-slint.exe").resolve(strict=True)
    screenshots = "--screenshots" in sys.argv[2:]
    cases = [arg for arg in sys.argv[2:] if arg not in ("--screenshots", "--gpu")]
    if not cases:
        run(exe, [])
        run(exe, ["--score-explorer"])
    for case in cases or LINKS:
        if case in ("viewer", "toolbox-viewer"):
            viewer_pages(exe, case == "viewer", "--gpu" in sys.argv[2:])
        else:
            test_link(exe, case, screenshots)
