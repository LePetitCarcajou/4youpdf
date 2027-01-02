"""Start a program on a Windows desktop of its own, which is never shown: its
windows, and those of every process it starts, neither appear nor take the
keyboard of whoever works on the machine. Used by the scripts of this folder
to start the application.

`start` also moves the calling thread to that desktop: window messages and
`EnumWindows` only reach the windows of the desktop of the thread, which the
scenario of the native picker needs (merge_pages.py).
"""

import ctypes
import ctypes.wintypes as wt
import subprocess
import sys

NAME = "fyp_ui_smoke"
GENERIC_ALL = 0x10000000
CREATE_UNICODE_ENVIRONMENT = 0x0400
WAIT_TIMEOUT = 0x102
INFINITE = 0xFFFFFFFF

user32 = ctypes.WinDLL("user32", use_last_error=True)
kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)


class STARTUPINFO(ctypes.Structure):
    _fields_ = [
        ("cb", wt.DWORD),
        ("lpReserved", wt.LPWSTR),
        ("lpDesktop", wt.LPWSTR),
        ("lpTitle", wt.LPWSTR),
        ("dwX", wt.DWORD),
        ("dwY", wt.DWORD),
        ("dwXSize", wt.DWORD),
        ("dwYSize", wt.DWORD),
        ("dwXCountChars", wt.DWORD),
        ("dwYCountChars", wt.DWORD),
        ("dwFillAttribute", wt.DWORD),
        ("dwFlags", wt.DWORD),
        ("wShowWindow", wt.WORD),
        ("cbReserved2", wt.WORD),
        ("lpReserved2", ctypes.c_void_p),
        ("hStdInput", wt.HANDLE),
        ("hStdOutput", wt.HANDLE),
        ("hStdError", wt.HANDLE),
    ]


class PROCESS_INFORMATION(ctypes.Structure):
    _fields_ = [("hProcess", wt.HANDLE), ("hThread", wt.HANDLE), ("dwProcessId", wt.DWORD), ("dwThreadId", wt.DWORD)]


user32.CreateDesktopW.restype = wt.HANDLE
user32.CreateDesktopW.argtypes = [wt.LPCWSTR, wt.LPCWSTR, ctypes.c_void_p, wt.DWORD, wt.DWORD, ctypes.c_void_p]
user32.SetThreadDesktop.argtypes = [wt.HANDLE]
kernel32.CreateProcessW.argtypes = [
    wt.LPCWSTR, wt.LPWSTR, ctypes.c_void_p, ctypes.c_void_p, wt.BOOL, wt.DWORD,
    ctypes.c_void_p, wt.LPCWSTR, ctypes.c_void_p, ctypes.c_void_p,
]  # fmt: skip
kernel32.WaitForSingleObject.argtypes = [wt.HANDLE, wt.DWORD]
kernel32.GetExitCodeProcess.argtypes = [wt.HANDLE, ctypes.c_void_p]
kernel32.TerminateProcess.argtypes = [wt.HANDLE, wt.UINT]
kernel32.CloseHandle.argtypes = [wt.HANDLE]

_desktop = None


def _open_desktop():
    """The desktop, made once and kept until this script ends."""
    global _desktop
    if _desktop is None:
        _desktop = user32.CreateDesktopW(NAME, None, None, 0, GENERIC_ALL, None)
        if not _desktop:
            raise ctypes.WinError(ctypes.get_last_error())
    return _desktop


class Process:
    """The part of `subprocess.Popen` the scripts use, which cannot name a
    desktop itself."""

    def __init__(self, handle, pid):
        self._handle = handle
        self.pid = pid

    def poll(self):
        if kernel32.WaitForSingleObject(self._handle, 0) == WAIT_TIMEOUT:
            return None
        code = wt.DWORD()
        kernel32.GetExitCodeProcess(self._handle, ctypes.byref(code))
        return code.value

    def wait(self, timeout=None):
        limit = INFINITE if timeout is None else int(timeout * 1000)
        if kernel32.WaitForSingleObject(self._handle, limit) == WAIT_TIMEOUT:
            raise subprocess.TimeoutExpired(f"process {self.pid}", timeout)
        return self.poll()

    def kill(self):
        kernel32.TerminateProcess(self._handle, 1)


def start(args, env, cwd):
    """Start `args` on the desktop that is never shown."""
    desktop = _open_desktop()
    if not user32.SetThreadDesktop(desktop):
        raise ctypes.WinError(ctypes.get_last_error())
    startup = STARTUPINFO()
    startup.cb = ctypes.sizeof(startup)
    startup.lpDesktop = NAME
    block = "".join(f"{k}={v}\0" for k, v in sorted(env.items(), key=lambda item: item[0].upper())) + "\0"
    environment = ctypes.create_unicode_buffer(block, len(block))
    line = ctypes.create_unicode_buffer(subprocess.list2cmdline(args))
    made = PROCESS_INFORMATION()
    if not kernel32.CreateProcessW(
        None, line, None, None, False, CREATE_UNICODE_ENVIRONMENT, environment, cwd, ctypes.byref(startup), ctypes.byref(made)
    ):
        raise ctypes.WinError(ctypes.get_last_error())
    kernel32.CloseHandle(made.hThread)
    return Process(made.hProcess, made.dwProcessId)


def visible_windows(pid):
    """Titles of the visible windows of process `pid` on the desktop of the
    user: none, when the application started here."""
    user32.OpenInputDesktop.restype = wt.HANDLE
    user32.OpenInputDesktop.argtypes = [wt.DWORD, wt.BOOL, wt.DWORD]
    user32.EnumDesktopWindows.argtypes = [wt.HANDLE, ctypes.c_void_p, wt.LPARAM]
    shown = []

    @ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
    def each(hwnd, _):
        owner = wt.DWORD()
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(owner))
        if owner.value == pid and user32.IsWindowVisible(hwnd):
            title = ctypes.create_unicode_buffer(256)
            user32.GetWindowTextW(hwnd, title, 256)
            shown.append(title.value)
        return True

    desktop = user32.OpenInputDesktop(0, False, 0x0041)  # DESKTOP_READOBJECTS | DESKTOP_ENUMERATE
    if not desktop:
        raise ctypes.WinError(ctypes.get_last_error())
    user32.EnumDesktopWindows(desktop, each, 0)
    user32.CloseDesktop(wt.HANDLE(desktop))
    return shown


if __name__ == "__main__":
    sys.exit("used by the scripts of tools/ui_smoke/")
