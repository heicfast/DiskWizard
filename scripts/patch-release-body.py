#!/usr/bin/env python3
"""One-off ops: patch a release body with a known-broken warning."""
import json
import subprocess
import sys

TAG = sys.argv[1] if len(sys.argv) > 1 else "v1.0.2"
WARNING = sys.argv[2] if len(sys.argv) > 2 else (
    "DO NOT INSTALL — known broken on Windows.\n\n"
    "The Windows release build silently failed to apply the simulator-exclusion "
    "alias (a vite alias that matched on Linux but not on the Windows builder), so "
    "this installer carries the dev simulator and a boot crash — the same "
    "blank-window class as v1.0.1. Install v1.1.1 or later instead.\n\n"
    "Everything below this line is the original (now known-inaccurate on Windows) body."
)

cred = (
    subprocess.run(
        ["git", "credential", "fill"],
        input="protocol=https\nhost=github.com\n\n",
        capture_output=True,
        text=True,
        check=True,
    )
    .stdout.split("password=")[1]
    .strip()
)
auth = ["-H", f"Authorization: Bearer {cred}", "-H", "Accept: application/vnd.github+json"]


def api(path, method="GET", data=None):
    cmd = ["curl", "-s", "-X", method, *auth, f"https://api.github.com/repos/heicfast/DiskWizard/{path}"]
    if data is not None:
        cmd += ["-H", "Content-Type: application/json", "-d", json.dumps(data)]
    out = subprocess.run(cmd, capture_output=True, text=True, check=True).stdout
    return json.loads(out)


releases = api("releases")
rel = next((r for r in releases if r["tag_name"] == TAG), None)
if rel is None:
    print(f"release {TAG} not found")
    sys.exit(1)
patched = api(f"releases/{rel['id']}", "PATCH", {"body": WARNING})
print(f"{TAG}: patched = {'DO NOT INSTALL' in (patched.get('body') or '')}")
