#!/usr/bin/env bash
set -euo pipefail
python3 "$(dirname "$0")/emulator-smoke.py" "${1:?pass fixture out directory}"

