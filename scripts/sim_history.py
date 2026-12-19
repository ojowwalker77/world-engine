#!/usr/bin/env python3
"""Keep one balance report in the sim history.

    sim_history.py REPORT_DIR HISTORY_DIR --commit SHA --date ISO --subject TEXT [--run URL]

REPORT_DIR is what `we-headless --report` wrote. HISTORY_DIR is a checkout of the
`sim-history` branch. This adds one line to `runs.jsonl` with the run's key numbers,
keeps the report itself under `runs/<date>-<commit>/` when its numbers differ from the
last kept report, and writes `README.md`, a plain list of every run, newest first, with
what changed since the run before.

Standard library only, so CI can run it without installing anything.
"""

import argparse
import hashlib
import json
import re
import shutil
from pathlib import Path

KEEP = ["report.md", "data.json", "checks.json", "emergence.json"]

# Old reports (before checks.json) only have their checks in report.md.
CHECK_LINE = re.compile(
    r"^- (ok|FAILS \(known\)|FAILS|skip[^:]*): ([^:]+): (-?[\d.]+) (.*?) \(real range (-?[\d.]+) to (-?[\d.]+)\)"
)


def read_checks(report: Path):
    path = report / "checks.json"
    if path.exists():
        return {
            c["name"]: {k: c[k] for k in ["value", "unit", "low", "high", "status"]}
            for c in json.loads(path.read_text())
        }
    checks = {}
    for line in (report / "report.md").read_text().splitlines():
        m = CHECK_LINE.match(line)
        if m:
            mark, name, value, unit, low, high = m.groups()
            status = {"ok": "ok", "FAILS (known)": "known", "FAILS": "fail"}.get(mark, "skip")
            checks[name] = {"value": float(value), "unit": unit, "low": float(low), "high": float(high), "status": status}
    return checks


def read_emergence(report: Path):
    """Things nobody wrote: each pattern's status (emerged, not_yet, cant_tell, written_in,
    waits_for_brains). Empty for reports from before emergence.json."""
    path = report / "emergence.json"
    if not path.exists():
        return {}
    return {e["key"]: e["status"] for e in json.loads(path.read_text())}


def summary(report: Path):
    data = json.loads((report / "data.json").read_text())
    months = data["months"]
    last = months[-12:]
    cover = {
        kind: round(sum(m["cover"][i] for m in last) / len(last), 1)
        for i, kind in enumerate(data["kinds"])
    }
    animals = {
        sp: round(sum(m["animals"][i] for m in months) / len(months), 2)
        for i, sp in enumerate(data["species"])
    }
    return {
        "seed": data["seed"],
        "land": data["land"],
        "years": data["years"],
        "seconds": data["seconds"],
        "warnings": len(data["warnings"]),
        "checks": read_checks(report),
        "emergence": read_emergence(report),
        "cover": cover,
        "animals": animals,
    }


def fingerprint(report: Path):
    """Same numbers, same fingerprint. Wall-clock time is left out: it changes every run."""
    data = json.loads((report / "data.json").read_text())
    data.pop("seconds", None)
    h = hashlib.sha256(json.dumps(data, sort_keys=True).encode())
    p = report / "checks.json"
    if p.exists():
        h.update(p.read_bytes())
    return h.hexdigest()[:16]


def num(x):
    return f"{x:.3g}" if abs(x) < 100 else f"{x:.0f}"


def changes(a, b):
    """What moved between two runs, in words, by group. Small wobbles (under 2 %) are left out."""
    groups = []

    def moved(x, y):
        return x is not None and y is not None and abs(y - x) > 0.05 and abs(y - x) > 0.02 * max(abs(x), abs(y))

    for group, label, new_word in [("checks", "checks", "new checks"), ("cover", "plants", "new plants"), ("animals", "animals", "new animals")]:
        old_g, new_g = a[group], b[group]
        val = (lambda v: v["value"]) if group == "checks" else (lambda v: v)
        out = []
        for k, v in new_g.items():
            if k in old_g and moved(val(old_g[k]), val(v)):
                out.append(f"{k} {num(val(old_g[k]))} → {num(val(v))}")
            if group == "checks" and k in old_g and old_g[k]["status"] != v["status"]:
                out.append(f"{k} now {v['status']}")
        if out:
            groups.append(f"{label}: " + ", ".join(out))
        added = [k for k in new_g if k not in old_g]
        gone = [k for k in old_g if k not in new_g]
        if added:
            groups.append(f"{new_word}: " + ", ".join(added))
        if gone:
            groups.append(f"{label} gone: " + ", ".join(gone))
    if a["warnings"] != b["warnings"]:
        groups.append(f"warnings {a['warnings']} → {b['warnings']}")
    return groups


def entry_text(e, prev):
    s = e["summary"]
    counts = {}
    for c in s["checks"].values():
        counts[c["status"]] = counts.get(c["status"], 0) + 1
    verdict = ", ".join(
        f"{counts[k]} {w}"
        for k, w in [("ok", "ok"), ("known", "known failures"), ("fail", "new failures"), ("skip", "skipped")]
        if counts.get(k)
    )
    speed = s["years"] / s["seconds"] if s["seconds"] else 0
    lines = [
        f"## {e['date'][:16].replace('T', ' ')} · {e['commit'][:7]} · {e['subject']}",
        "",
        f"Seed {s['seed']}, {s['land']}, {s['years']} years ({speed:.1f} years a second). "
        f"Checks: {verdict}. Warnings: {s['warnings']}.",
        "",
    ]
    if prev is None:
        lines.append("First run kept.")
    else:
        moved = changes(prev["summary"], s)
        lines += (
            ["Changed since the run before:", ""] + [f"- {m}" for m in moved]
            if moved
            else ["Same numbers as the run before."]
        )
    lines += [
        "",
        "Numbers:",
        "",
        "- checks: "
        + ", ".join(
            f"{n} {num(c['value'])}{'' if c['status'] == 'ok' else ' (' + c['status'] + ')'}"
            for n, c in s["checks"].items()
        ),
        "- plants, % of the land in the last year: "
        + ", ".join(f"{k} {v}" for k, v in s["cover"].items()),
        "- animals on the land, mean: " + ", ".join(f"{k} {v}" for k, v in s["animals"].items()),
        f"- report: [{e['folder']}]({e['folder']}/report.md)"
        + (f", [CI run]({e['run']})" if e.get("run") else ""),
        "",
    ]
    return "\n".join(lines)


def readme(entries):
    head = [
        "# Sim history",
        "",
        "Every balance report CI makes on main (`we-headless --report --check`), newest first.",
        "Each run's numbers are one line of `runs.jsonl`; the report itself is kept under `runs/`",
        "whenever its numbers differ from the last one kept. Written by `scripts/sim_history.py`.",
        "",
    ]
    body = []
    for i in range(len(entries) - 1, -1, -1):
        # Compare with the run before on the same seed, land and length.
        e = entries[i]
        key = (e["summary"]["seed"], e["summary"]["land"], e["summary"]["years"])
        prev = next(
            (
                p
                for p in reversed(entries[:i])
                if (p["summary"]["seed"], p["summary"]["land"], p["summary"]["years"]) == key
            ),
            None,
        )
        body.append(entry_text(e, prev))
    return "\n".join(head + body)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("report", type=Path)
    ap.add_argument("history", type=Path)
    ap.add_argument("--commit", required=True)
    ap.add_argument("--date", required=True)
    ap.add_argument("--subject", default="")
    ap.add_argument("--run", default="")
    a = ap.parse_args()

    runs = a.history / "runs.jsonl"
    entries = [json.loads(l) for l in runs.read_text().splitlines() if l.strip()] if runs.exists() else []
    if any(e["commit"] == a.commit for e in entries):
        print(f"{a.commit[:7]} is already in the history")
        return

    fp = fingerprint(a.report)
    same = next((e for e in reversed(entries) if e["fingerprint"] == fp), None)
    if same:
        folder = same["folder"]
    else:
        folder = f"runs/{a.date[:10]}-{a.commit[:7]}"
        dest = a.history / folder
        dest.mkdir(parents=True, exist_ok=True)
        for name in KEEP:
            if (a.report / name).exists():
                shutil.copy2(a.report / name, dest / name)

    entry = {
        "date": a.date,
        "commit": a.commit,
        "subject": a.subject,
        "run": a.run,
        "folder": folder,
        "fingerprint": fp,
        "summary": summary(a.report),
    }
    entries.append(entry)
    a.history.mkdir(parents=True, exist_ok=True)
    with runs.open("a") as f:
        f.write(json.dumps(entry, ensure_ascii=False) + "\n")
    (a.history / "README.md").write_text(readme(entries))
    print(f"kept {a.commit[:7]} in {folder}")


if __name__ == "__main__":
    main()
