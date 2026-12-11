# SPDX-License-Identifier: MPL-2.0

import subprocess
import sys


def test_deep_loads_with_small_stack():
    if sys.platform != "linux":
        return

    for opening, closing in ((b"[", b"]"), (b'{"a":', b"}")):
        payload = opening * 1024 + b"0" + closing * 1024
        # Import before limiting the stack so only loads() runs on the small stack.
        code = (
            "import os\n"
            "import threading\n"
            "import xorjson\n"
            "result = []\n"
            f"def run(): result.append(xorjson.loads({payload!r}))\n"
            "threading.stack_size(max(64 * 1024, os.sysconf('SC_THREAD_STACK_MIN')))\n"
            "thread = threading.Thread(target=run)\n"
            "thread.start()\n"
            "thread.join()\n"
            "value = result[0]\n"
            "for _ in range(1024):\n"
            "    value = value[0] if isinstance(value, list) else value['a']\n"
            "assert value == 0\n"
        )
        result = subprocess.run(
            [sys.executable, "-c", code],
            check=False,
            capture_output=True,
        )
        assert result.returncode == 0, (result.returncode, result.stderr)


if __name__ == "__main__":
    test_deep_loads_with_small_stack()
