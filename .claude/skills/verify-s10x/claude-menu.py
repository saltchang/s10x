#!/usr/bin/env python3
"""Type into an interactive Claude Code session and save its raw screen output for `screenshot.py tui`.

Usage: claude-menu.py <plugin dir> <text to type> <out file>
Run it from the directory the session should open in. It quits the session after about 20 seconds.
"""
import fcntl, os, pty, select, signal, struct, sys, termios, time

plugin, text, out = sys.argv[1:4]
# Inherited markers would make this a child of the caller's session.
for var in ("CLAUDECODE", "CLAUDE_CODE_CHILD_SESSION", "CLAUDE_CODE_ENTRYPOINT"):
    os.environ.pop(var, None)
pid, fd = pty.fork()
if pid == 0:
    os.execvp("claude", ["claude", "--plugin-dir", plugin, "--setting-sources", "project,local"])
fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", 40, 110, 0, 0))
buf = bytearray()


def pump(seconds):
    end = time.time() + seconds
    while time.time() < end:
        if select.select([fd], [], [], 0.2)[0]:
            try:
                buf.extend(os.read(fd, 65536))
            except OSError:
                return


pump(12)
for ch in text:
    os.write(fd, ch.encode())
    pump(0.15)
pump(4)
with open(out, "wb") as f:
    f.write(buf)
os.kill(pid, signal.SIGTERM)
os.waitpid(pid, 0)
