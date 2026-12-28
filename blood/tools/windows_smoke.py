"""Opens the Windows app and uses it the way a person would, saving a screenshot of each step.

    python windows_smoke.py ChessTutor.exe shots
"""

import ctypes
import json
import os
import pathlib
import subprocess
import sys
import time
from ctypes import wintypes

from PIL import ImageGrab

user32 = ctypes.windll.user32
user32.SetProcessDPIAware()
exe, shots = pathlib.Path(sys.argv[1]).resolve(), pathlib.Path(sys.argv[2])
shots.mkdir(exist_ok=True)
settings = pathlib.Path(os.environ["APPDATA"]) / "chess-tutor" / "settings.json"


def screen_size(width, height):
    """The runner's desktop starts out smaller than the app's window."""

    class DEVMODE(ctypes.Structure):
        _fields_ = [
            ("name", wintypes.WCHAR * 32), ("spec", wintypes.WORD), ("driver", wintypes.WORD),
            ("size", wintypes.WORD), ("extra", wintypes.WORD), ("fields", wintypes.DWORD),
            ("skip1", ctypes.c_byte * 16), ("skip2", ctypes.c_short * 5), ("form", wintypes.WCHAR * 32),
            ("logpixels", wintypes.WORD), ("bits", wintypes.DWORD), ("width", wintypes.DWORD),
            ("height", wintypes.DWORD), ("skip3", wintypes.DWORD * 10),
        ]

    mode = DEVMODE(size=ctypes.sizeof(DEVMODE), fields=0x180000, width=width, height=height)
    print("resolution change:", user32.ChangeDisplaySettingsW(ctypes.byref(mode), 0))


def find_window():
    for _ in range(100):
        hwnd = user32.FindWindowW(None, "Chess Tutor")
        if hwnd:
            return hwnd
        if app.poll() is not None:
            sys.exit(f"the app stopped with code {app.returncode}")
        time.sleep(0.2)
    sys.exit("no window appeared")


def origin():
    p = wintypes.POINT(0, 0)
    user32.ClientToScreen(hwnd, ctypes.byref(p))
    return p.x, p.y


def shot(name):
    x, y = origin()
    ImageGrab.grab((x, y, x + 1220, y + 800), all_screens=True).save(shots / f"{name}.png")
    if app.poll() is not None:
        sys.exit(f"the app stopped with code {app.returncode} by step {name}")


def click(x, y, wait=0.6):
    ox, oy = origin()
    user32.SetCursorPos(ox + x, oy + y)
    time.sleep(0.1)
    user32.mouse_event(2, 0, 0, 0, 0)
    time.sleep(0.05)
    user32.mouse_event(4, 0, 0, 0, 0)
    time.sleep(wait)


def type_text(text):
    for ch in text:
        user32.keybd_event(user32.VkKeyScanW(ord(ch)) & 0xFF, 0, 0, 0)
        user32.keybd_event(user32.VkKeyScanW(ord(ch)) & 0xFF, 0, 2, 0)
        time.sleep(0.05)


screen_size(1600, 1200)
started = time.time()
app = subprocess.Popen([str(exe)])
hwnd = find_window()
print(f"window after {time.time() - started:.1f}s")
user32.SetWindowPos(hwnd, 0, 40, 40, 0, 0, 1)
user32.SetForegroundWindow(hwnd)
time.sleep(3)
shot("1-start")
app.terminate()
