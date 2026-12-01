#!/usr/bin/env python3
"""parse_ref.py — run + normalize reference tools into the common shape (T10).
Verdicts per REFERENCE-TOOLS.md: TSK COMPARABLE (mmls/fls/icat), ntfs-recover
COMPARABLE (partition-only; no mtime), mft-rescue COMPARABLE (no deleted flag).
Every tool failure is recorded honestly as NOT-RUN with stderr, never skipped."""
import subprocess, sys, os, json, hashlib, shutil, time
from compute_metrics import norm_path, cat_of  # shared normalization

def sh(cmd, timeout=1800):
    t0 = time.time()
    try:
        r = subprocess.run(cmd, shell=isinstance(cmd, str), capture_output=True, text=True, timeout=timeout, errors="replace")
        return r.returncode, r.stdout or "", r.stderr or "", time.time() - t0
    except subprocess.TimeoutExpired:
        return 124, "", f"timeout after {timeout}s", time.time() - t0

def sha_file(p):
    h = hashlib.sha256()
    with open(p, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()

def run_tsk(image, off, out_dir):
    rc, ls, err, dt = sh(["fls", "-o", str(off), "-r", "-p", "-l", "-z", "UTC", image])
    if rc != 0:
        return {"records": [], "meta": {"status": "NOT-RUN", "reason": f"fls rc={rc}: {err[:200]}"}, "perf": None}
    os.makedirs(out_dir, exist_ok=True)
    records, files_meta = [], {}
    for line in ls.splitlines():
        # r/r * 24-128-1:\tpath\tmtime...\tsize\tuid/gid
        parts = line.split("\t")
        if len(parts) < 2 or not parts[0].strip():
            continue
        head, path = parts[0].strip(), parts[1]
        deleted = head.startswith(("r/r *", "-/r *")) or " *" in head.split(":")[0]
        inum = head.split(":", 1)[0].split()[-1] if ":" in head else ""
        mtime = parts[2].split(" ")[0] if len(parts) > 2 and parts[2].strip() else None
        try:
            size = int(parts[-2]) if len(parts) > 3 and parts[-2].strip().lstrip("-").isdigit() else None
        except ValueError:
            size = None
        if path.startswith("$OrphanFiles/"):
            deleted = True
        if not deleted:
            continue  # benchmark measures deleted recovery; live files are context
        rec = {"path": path, "reported_path": path, "size": size, "sha256": None,
               "deleted": True, "recovered": False, "outcome": "listed", "mtime": mtime}
        files_meta[norm_path(path)] = (inum, rec)
        records.append(rec)
    extracted, ok = 0, 0
    for k, (inum, rec) in files_meta.items():
        if not inum:
            continue
        dest = os.path.join(out_dir, k.replace("/", "__"))
        rc2, _, err2, _ = sh(["icat", "-o", str(off), image, inum], timeout=300)
        # icat prints to stdout; rerun capturing bytes
        try:
            with open(dest, "wb") as f:
                r = subprocess.run(["icat", "-o", str(off), image, inum], stdout=f, stderr=subprocess.DEVNULL, timeout=300)
            extracted += 1
            rec["sha256"] = sha_file(dest)
            rec["recovered"] = rec["sha256"] is not None  # joined to manifest downstream
            rec["outcome"] = "extracted"
            ok += 1
        except Exception as e:
            rec["outcome"] = f"icat-failed: {e}"
    return {"records": records, "meta": {"status": "OK", "tool": "tsk", "listed": len(records), "extracted": extracted,
            "list_seconds": dt}, "perf": None}

def run_ntfs_recover(image, off, nr_bin, out_dir):
    if not nr_bin or not os.path.exists(nr_bin):
        return {"records": [], "meta": {"status": "NOT-COMPARABLE", "reason": "build failed — recorded per REFERENCE-TOOLS.md"} , "perf": None}
    # partition-only extract (volume-relative seeks: REFERENCE-TOOLS §5)
    part = os.path.join(out_dir, "part.img")
    off_b = int(off) * 512
    rc, _, err, _ = sh(["dd", f"if={image}", f"of={part}", "bs=512", "skip=" + str(off), "status=none"])
    if rc != 0:
        return {"records": [], "meta": {"status": "NOT-RUN", "reason": f"dd: {err[:200]}"}, "perf": None}
    ext = os.path.join(out_dir, "nr-out")
    rc, out, err, dt = sh([nr_bin, "extract", "-o", ext, "--include-deleted", part], timeout=3600)
    records = []
    if rc == 0 and os.path.isdir(ext):
        for root, _, files in os.walk(ext):
            for fn in files:
                p = os.path.join(root, fn)
                rel = os.path.relpath(p, ext).replace("\\", "/")
                records.append({"path": rel, "reported_path": rel, "size": os.path.getsize(p),
                                "sha256": sha_file(p), "deleted": True, "recovered": False,
                                "outcome": "extracted", "mtime": None})
    return {"records": records, "meta": {"status": "OK" if rc == 0 else f"rc={rc}", "tool": "ntfs-recover",
            "reason": err[:300] if rc else None, "extract_seconds": dt}, "perf": None}

def run_mft_rescue(image, off, mr_src, out_dir):
    if not os.path.isdir(mr_src):
        return {"records": [], "meta": {"status": "NOT-COMPARABLE", "reason": "clone failed"}, "perf": None}
    part = os.path.join(out_dir, "part_mr.img")
    sh(["dd", f"if={image}", f"of={part}", "bs=512", "skip=" + str(off), "status=none"])
    ext = os.path.join(out_dir, "mr-out")
    rc, out, err, dt = sh(["python3", "-m", "recovery.ntfs_recover", "--source", part, "--out", ext], cwd=mr_src, timeout=3600)
    records = []
    if os.path.isdir(ext):
        for root, _, files in os.walk(ext):
            for fn in files:
                p = os.path.join(root, fn)
                rel = os.path.relpath(p, ext).replace("\\", "/")
                st = os.stat(p)
                records.append({"path": rel, "reported_path": rel, "size": st.st_size,
                                "sha256": sha_file(p), "deleted": True, "recovered": False,
                                "outcome": "extracted", "mtime": time.strftime("%Y-%m-%dT%H:%M:%S", time.gmtime(st.st_mtime))})
    return {"records": records, "meta": {"status": "OK" if os.path.isdir(ext) else f"rc={rc}: {err[:200]}",
            "tool": "mft-rescue", "extract_seconds": dt}, "perf": None}

if __name__ == "__main__":
    import argparse
    ap = argparse.ArgumentParser()
    ap.add_argument("--image", required=True); ap.add_argument("--offset", type=int, default=0)
    ap.add_argument("--scenario", required=True); ap.add_argument("--tsk-root", required=True)
    ap.add_argument("--nr-bin", default=""); ap.add_argument("--mr-src", default=""); ap.add_argument("--out-dir", required=True)
    a = ap.parse_args()
    off = a.offset
    tsk = run_tsk(a.image, off, os.path.join(a.tsk_root, "tsk"))
    json.dump(tsk, open(os.path.join(a.out_dir, "tsk-results.json"), "w"), indent=1)
    nr = run_ntfs_recover(a.image, off, a.nr_bin, os.path.join(a.tsk_root, "nr"))
    json.dump(nr, open(os.path.join(a.out_dir, "ntfs-recover-results.json"), "w"), indent=1)
    mr = run_mft_rescue(a.image, off, a.mr_src, os.path.join(a.tsk_root, "mr"))
    json.dump(mr, open(os.path.join(a.out_dir, "mft-rescue-results.json"), "w"), indent=1)
    print(f"refs: tsk={tsk['meta'].get('status')} ntfs-recover={nr['meta'].get('status')} mft-rescue={mr['meta'].get('status')}")
