"""Start a board-vision service in its own POSIX session and report its PID."""

import subprocess
import sys

if __name__ == "__main__":
    log_path, *command = sys.argv[1:]
    with open(log_path, "ab") as log:
        service = subprocess.Popen(
            command, stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT,
            start_new_session=True,
        )
    print(service.pid)
