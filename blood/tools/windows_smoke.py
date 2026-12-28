"""Opens the Windows app and uses it the way a person would, saving a screenshot of each step.

    python windows_smoke.py ChessTutor.exe shots [settings folder]

The Blood and Rust apps are laid out alike, so this drives either one.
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
folder = sys.argv[3] if len(sys.argv) > 3 else "chess-tutor"
settings = pathlib.Path(os.environ["APPDATA"]) / folder / "settings.json"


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


def drag(x, y, to_x, to_y, step=0.03):
    ox, oy = origin()
    user32.SetCursorPos(ox + x, oy + y)
    time.sleep(0.1)
    user32.mouse_event(2, 0, 0, 0, 0)
    for i in range(1, 11):
        time.sleep(step)
        user32.SetCursorPos(ox + x + (to_x - x) * i // 10, oy + y + (to_y - y) * i // 10)
    user32.mouse_event(4, 0, 0, 0, 0)
    time.sleep(0.6)


def type_text(text):
    for ch in text:
        user32.keybd_event(user32.VkKeyScanW(ord(ch)) & 0xFF, 0, 0, 0)
        user32.keybd_event(user32.VkKeyScanW(ord(ch)) & 0xFF, 0, 2, 0)
        time.sleep(0.05)


def play(move):
    """`e2e4`, with White at the bottom."""
    for file, rank in (move[0:2], move[2:4]):
        click(42 + 82 * (ord(file) - 97) + 41, 48 + 82 * (8 - int(rank)) + 41, 0.3)


def tab(n):
    click((777, 898, 1019, 1139)[n], 38)


settings.unlink(missing_ok=True)
screen_size(1600, 1200)
started = time.time()
app = subprocess.Popen([str(exe)])
hwnd = find_window()
print(f"window after {time.time() - started:.1f}s")
user32.SetWindowPos(hwnd, 0, 40, 40, 0, 0, 1)
user32.SetForegroundWindow(hwnd)
time.sleep(3)
shot("1-start")

# Only the Rust app has a 3D board: turn it, then go back to the flat one. The runner has no graphics
# card, so each picture of it takes seconds to draw.
if folder == "chess-tutor-rust":
    click(570, 760, 8)
    drag(370, 400, 470, 380, 1)
    time.sleep(10)
    shot("1b-3d-board")
    click(570, 760, 4)

# Fetch Stockfish through the app itself. The button moves down when there is a note above it.
tab(3)
shot("2-setup")
click(938, 194)
click(938, 222)
for _ in range(240):
    if settings.exists() and "stockfish" in json.loads(settings.read_text())["engine"]:
        break
    time.sleep(1)
else:
    shot("3-no-stockfish")
    sys.exit("Stockfish was not installed")
print(f"Stockfish installed after {time.time() - started:.0f}s")
time.sleep(4)
shot("3-stockfish")

tab(0)
play("e2e4")
time.sleep(4)
play("d1g4")
time.sleep(6)
shot("4-play")

tab(1)
if "rust" in folder:
    shot("5-openings")
    click(950, 270, 1.5)
    shot("5-course")
    click(950, 420, 1.5)
    click(756, 268)
    shot("5-lesson")
    click(765, 86, 1)
    click(765, 86, 1)
    click(1128, 142, 1.5)
    shot("5-map")
    click(570, 760, 10)
    shot("5-map-3d")
    click(570, 760, 4)
else:
    click(900, 190, 1.5)
    shot("5-opening")

# chess.com may turn a data centre away, so this step only shows what happened.
tab(2)
click(900, 87)
type_text("hikaru")
click(1151, 87, 20)
shot("6-chess-com")
click(900, 230, 25)
shot("7-review")
# Only the Rust app has a page of moves; its graph opens the move that is clicked.
click(920, 89)
click(1000, 200, 4)
shot("7-review-moves")
if "rust" in folder:
    click(570, 760, 10)
    shot("7-review-3d")
    click(570, 760, 4)
click(1122, 710, 25)
shot("8-claude")

app.terminate()
