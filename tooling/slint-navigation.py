"""Exercise native X buttons against only the disposable --workflows window on Windows."""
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
            if title.value in ("osu! Toolbox", "Score Explorer"):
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
    run(exe, [])
    run(exe, ["--score-explorer"])
