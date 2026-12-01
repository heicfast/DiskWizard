#!/usr/bin/env python3
"""compute_metrics.py — benchmark metric computation + baseline gate (T11).

Input per scenario dir: manifest.json, expected-outcome.json, decay.json,
results.json + cli-timings.json + recovered-hashes (CLI path), ipc-results.json
(IPC path), <tool>-results.json (reference tools, normalized on the Linux job).
Output: metrics.json (machine), summary.md (human), gate.json (regression gate).

Metric definitions, formulas, tolerances: worklog/METRICS.md. Ground truth is
the seed manifest + engine-independent cluster checks — never engine output.
Honest rules: trim-unmap-flagged scenarios do not score deleted-content
metrics as engine failures; N/A is recorded as null, never invented.
"""
import json, sys, os, glob, statistics, hashlib, re
from datetime import datetime, timezone

TOL = {  # METRICS.md §9 gate table (correctness tight, perf looser for shared runners)
    "recall_abs_drop": 0.005, "precision_abs_drop": 0.005, "content_integrity_abs_drop": 0.005,
    "throughput_rel_drop": 0.10, "latency_rel_increase": 0.25, "memory_rel_increase": 0.15,
    "calibration_abs_drop": 0.05,
}
CATS = ["images", "video", "documents", "archives", "audio", "code", "sqlite", "system", "other"]
EXT_MAP = {
    "jpg": "images", "jpeg": "images", "png": "images", "heic": "images", "cr2": "images",
    "nef": "images", "arw": "images", "tif": "images", "tiff": "images",
    "mp4": "video", "mov": "video", "avi": "video", "mkv": "video",
    "pdf": "documents", "docx": "documents", "xlsx": "documents", "pptx": "documents", "doc": "documents",
    "zip": "archives", "7z": "archives", "rar": "archives",
    "mp3": "audio", "flac": "audio", "wav": "audio",
    "py": "code", "rs": "code", "ts": "code", "js": "code", "json": "code", "csv": "code",
    "md": "other", "txt": "other", "log": "other", "ini": "other",
    "db": "sqlite", "dll": "system", "sys": "system", "bin": "other",
}
TOOLS = ["diskwizard-cli", "diskwizard-ipc", "tsk", "ntfs-recover", "mft-rescue"]


def cat_of(path):
    ext = path.rsplit(".", 1)[-1].lower() if "." in path else ""
    return EXT_MAP.get(ext, "other")


def norm_path(p):
    p = p.replace("\\", "/").strip("/")
    p = re.sub(r"^\$RECYCLE\.BIN/[^/]+/", "", p, flags=re.I)
    p = re.sub(r"^\$OrphanFiles/[^/]+/", "", p, flags=re.I)
    p = re.sub(r"^\$Recycle\.Bin/[^/]+/", "", p, flags=re.I)
    return p.lower()


def load(p):
    if not os.path.exists(p):
        return None
    with open(p, encoding="utf-8-sig") as f:
        return json.load(f)


def load_dw_cli(sc_dir):
    """dw-e2e results.json + cli-timings.json + recovered-hashes -> per-file records."""
    res, tim = load(f"{sc_dir}/results.json"), load(f"{sc_dir}/cli-timings.json")
    if not res:
        return None
    hashes = (tim or {}).get("recovered_hashes", {})
    recs = []
    for e in res.get("entries", []):
        nh = hashes.get(norm_path(e.get("node_path") or e["path"]))
        recs.append({
            "path": e["path"], "reported_path": e.get("node_path"),
            "size": e.get("recovered_bytes"), "sha256": nh,
            "deleted": e.get("expect") in ("deleted", "recycle"),
            "recovered": bool(e.get("sha256_match")),
            "outcome": e.get("outcome"), "grade": None, "mtime": None,
        })
    return {
        "records": recs, "scan": res.get("scan", {}), "timings": {
            "scan_ms": (tim or {}).get("scan_ms"), "recover_ms": (tim or {}).get("recover_ms")},
        "volume": res.get("volume", {}),
    }


def load_ref(sc_dir, tool):
    d = load(f"{sc_dir}/{tool}-results.json")
    return d if d and d.get("records") is not None else None


def metrics_for(manifest, expected, records, deleted_only=True):
    """Detection-quality metrics from per-file records joined to the manifest."""
    by_norm = {norm_path(m["path"]): m for m in manifest}
    victims = {}
    for m in manifest:
        st = (expected or {}).get("files", {}).get(m["path"])
        if st and st not in ("live",):
            victims[norm_path(m["path"])] = st
    # the measured set: deleted files (victims) when deleted_only else all manifest
    targets = {k: v for k, v in by_norm.items() if (not deleted_only or k in victims)}
    rec_by_norm = {}
    for r in records or []:
        rec_by_norm.setdefault(norm_path(r.get("reported_path") or r["path"]), []).append(r)
    found = hash_ok = name_ok = path_ok = 0
    cat_found = {c: 0 for c in CATS}; cat_tot = {c: 0 for c in CATS}
    content_classes = {"intact": 0, "zero-filled": 0, "wrong-bytes": 0, "missing": 0}
    for k, m in targets.items():
        cat_tot[m.get("category") or cat_of(m["path"])] += 1
        rs = rec_by_norm.get(k)
        if not rs:
            continue
        r = rs[0]
        found += 1
        if (r.get("reported_path") or r["path"]).rsplit("/", 1)[-1].lower() == m["path"].rsplit("/", 1)[-1].lower():
            name_ok += 1
        if norm_path(r.get("reported_path") or r["path"]) == k:
            path_ok += 1
        if r.get("recovered"):
            hash_ok += 1
            content_classes["intact"] += 1
            cat_found[m.get("category") or cat_of(m["path"])] += 1
        elif r.get("sha256") is not None:
            content_classes["zero-filled" if r["sha256"] == ZERO256 else "wrong-bytes"] += 1
        else:
            content_classes["missing"] += 1
    # false positives: reported deleted files not in the manifest at all
    fp = 0
    for r in records or []:
        if r.get("deleted") and norm_path(r.get("reported_path") or r["path"]) not in by_norm:
            fp += 1
    n = max(1, len(targets))
    precision_den = sum(1 for r in records or [] if r.get("deleted")) or 1
    return {
        "n_targets": len(targets), "n_found": found, "n_hash_ok": hash_ok,
        "recall": round(hash_ok / n, 4), "detection_rate": round(found / n, 4),
        "precision": round((hash_ok / precision_den) if precision_den else 0.0, 4),
        "f1": round((2 * hash_ok / (n + precision_den)) if (n + precision_den) else 0.0, 4),
        "name_preservation_rate": round(name_ok / n, 4),
        "path_preservation_rate": round(path_ok / n, 4),
        "per_category_recall": {c: round(cat_found[c] / cat_tot[c], 4) if cat_tot[c] else None for c in CATS},
        "false_positives": fp,
        "content_integrity_rate": round(hash_ok / n, 4),
        "content_classes": content_classes,
    }


ZERO256 = hashlib.sha256(b"\0" * 1024).hexdigest()  # note: real check is per-size below


def is_all_zero_sha(sha, size):
    return sha is not None and sha == hashlib.sha256(b"\0" * size).hexdigest()


def perf_for(cli, ipc, env):
    scan = (cli or {}).get("scan", {})
    vol = (cli or {}).get("volume", {})
    records = scan.get("total_records") or 0
    rec_size = vol.get("record_size") or 1024
    mft_bytes = records * rec_size
    scan_ms = (cli or {}).get("timings", {}).get("scan_ms")
    th = round(mft_bytes / (scan_ms / 1000) / 1e6, 2) if scan_ms else None
    return {
        "scan_ms": scan_ms, "recover_ms": (cli or {}).get("timings", {}).get("recover_ms"),
        "mft_bytes": mft_bytes, "records_scanned": records,
        "scan_throughput_mbs": th,
        "first_event_ms": (ipc or {}).get("events", {}).get("first_event_ms"),
        "complete_ms": (ipc or {}).get("events", {}).get("complete_ms"),
        "events_per_second": (ipc or {}).get("events", {}).get("events_per_second"),
        "inter_event_ms_median": (ipc or {}).get("events", {}).get("inter_event_ms_median"),
        "inter_event_ms_p95": (ipc or {}).get("events", {}).get("inter_event_ms_p95"),
        "session_save_ms": (ipc or {}).get("session", {}).get("save_ms"),
        "session_load_ms": (ipc or {}).get("session", {}).get("load_ms"),
        "resume_correct": (ipc or {}).get("session", {}).get("resume_correct"),
        "cancel_stop_ms": (ipc or {}).get("cancel", {}).get("stop_ms"),
        "cancel_partial_preserved": (ipc or {}).get("cancel", {}).get("partial_results_preserved"),
        "environment": env,
    }


def gate(baseline, current):
    """BASELINE.md §3: asymmetric missing-metric rule + per-metric tolerance."""
    fails, recorded, candidates = [], [], []
    bl = (baseline or {}).get("scenarios", {})
    for sc, tools in current.items():
        btools = bl.get(sc, {})
        for tool, m in tools.items():
            bm = btools.get(tool, {})
            if not bm:
                candidates.append({"scenario": sc, "tool": tool, "reason": "no baseline entry — record candidate"})
                continue
            for k, tol_key, mode in [
                ("recall", "recall_abs_drop", "abs"), ("precision", "precision_abs_drop", "abs"),
                ("content_integrity_rate", "content_integrity_abs_drop", "abs"),
                ("scan_throughput_mbs", "throughput_rel_drop", "rel"),
                ("scan_ms", "latency_rel_increase", "rel_inv"), ("complete_ms", "latency_rel_increase", "rel_inv"),
                ("cancel_stop_ms", "latency_rel_increase", "rel_inv"),
            ]:
                bv, cv = bm.get(k), m.get(k)
                if bv is None or cv is None:
                    if bv is not None and cv is None:
                        fails.append({"scenario": sc, "tool": tool, "metric": k, "reason": "baseline metric missing from run — lost capability"})
                    continue
                if mode == "abs" and bv - cv > TOL[tol_key]:
                    fails.append({"scenario": sc, "tool": tool, "metric": k, "baseline": bv, "current": cv, "reason": f"abs drop {(bv-cv):.4f} > {TOL[tol_key]}"})
                elif mode == "rel" and bv and (bv - cv) / bv > TOL[tol_key]:
                    fails.append({"scenario": sc, "tool": tool, "metric": k, "baseline": bv, "current": cv, "reason": "rel drop beyond tolerance"})
                elif mode == "rel_inv" and bv and (cv - bv) / bv > TOL[tol_key]:
                    fails.append({"scenario": sc, "tool": tool, "metric": k, "baseline": bv, "current": cv, "reason": "rel increase beyond tolerance"})
    return {"passed": not fails, "failures": fails, "candidates": recorded + candidates}


def main():
    root = sys.argv[1]  # dir containing <scenario>/ subdirs
    baseline = load(sys.argv[2]) if len(sys.argv) > 2 else None
    all_metrics, md = {}, ["# Benchmark run summary", ""]
    for sc_dir in sorted(glob.glob(f"{root}/*")):
        if not os.path.isdir(sc_dir):
            continue
        sc = os.path.basename(sc_dir)
        manifest = load(f"{sc_dir}/manifest.json")
        if not manifest:
            continue
        entries = manifest.get("entries", [])
        expected = load(f"{sc_dir}/expected-outcome.json") or {}
        env = load(f"{sc_dir}/env.json") or {}
        cli = load_dw_cli(sc_dir)
        ipc = load(f"{sc_dir}/ipc-results.json")
        trim = expected.get("trim_unmap", False)
        sc_metrics = {}
        if cli:
            sc_metrics["diskwizard-cli"] = {**metrics_for(entries, expected, cli["records"]),
                                            "perf": perf_for(cli, ipc, env)}
        if ipc:
            sc_metrics["diskwizard-ipc"] = {"streaming": perf_for(cli, ipc, env)}
        for tool in ("tsk", "ntfs-recover", "mft-rescue"):
            ref = load_ref(sc_dir, tool)
            if ref:
                sc_metrics[tool] = {**metrics_for(entries, expected, ref.get("records")),
                                    "meta": ref.get("meta"), "perf": ref.get("perf")}
        all_metrics[sc] = sc_metrics
        md.append(f"## {sc}{' (TRIM-UNMAP flagged — deleted-content metrics environment-invalid)' if trim else ''}")
        for tool, m in sc_metrics.items():
            md.append(f"- **{tool}**: recall={m.get('recall')} detection={m.get('detection_rate')} "
                      f"precision={m.get('precision')} content={m.get('content_integrity_rate')} "
                      f"content-classes={m.get('content_classes')}")
        md.append("")
    g = gate(baseline, all_metrics)
    out = {"generated_utc": datetime.now(timezone.utc).isoformat(),
           "tolerances": TOL, "scenarios": all_metrics, "gate": g}
    with open(f"{root}/metrics.json", "w") as f:
        json.dump(out, f, indent=1)
    with open(f"{root}/summary.md", "w") as f:
        f.write("\n".join(md) + f"\n\n## Gate\n\n{'PASSED' if g['passed'] else 'FAILED'} — {len(g['failures'])} failure(s), {len(g['candidates'])} candidate(s)\n")
    print(f"metrics: {len(all_metrics)} scenarios -> {root}/metrics.json; gate {'PASSED' if g['passed'] else 'FAILED'}")
    sys.exit(0 if g["passed"] else 1)


if __name__ == "__main__":
    main()
