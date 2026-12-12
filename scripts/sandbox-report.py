import json
import math
import os
import sys

out, previous = sys.argv[1], sys.argv[2]

def load(folder, name):
    try:
        with open(os.path.join(folder, name)) as f:
            return json.load(f)
    except (OSError, ValueError, TypeError):
        return None

steps = []
with open(os.path.join(out, "steps.tsv")) as f:
    for line in f:
        name, status, seconds = line.rstrip("\n").split("\t")
        steps.append((name, int(status), int(seconds)))

failures = []
lines = ["# Squiggle sandbox", "", f"Run `{os.path.basename(out)}`" +
         (f", compared with `{os.path.basename(previous)}`." if previous else ", the first one."), ""]

lines += ["## Steps", "", "| step | result | time |", "|---|---|---|"]
for name, status, seconds in steps:
    lines.append(f"| {name} | {'ok' if status == 0 else '**failed**'} | {seconds}s |")
    if status != 0:
        failures.append(f"{name} failed (see {name}.txt)")
lines.append("")

def valid(name, row):
    if not isinstance(row, dict):
        return False
    def label(key):
        return isinstance(row.get(key), str) and bool(row[key].strip())
    def counts(*keys):
        return all(type(row.get(k)) is int and row[k] >= 0 for k in keys)
    def number(key):
        value = row.get(key)
        return type(value) in (int, float) and 0 <= value < math.inf

    if name in ("models.json", "bench.json"):
        return (label("route") and counts("cases", "runs", "failed") and row["cases"] > 0
                and row["runs"] > 0 and number("p95")
                and all(number(k) and row[k] <= 1 for k in ("exact", "precision", "f05", "same"))
                and (row.get("cost_per_1k") is None or number("cost_per_1k")))
    if name == "e2e.json":
        return (label("app") and label("name") and isinstance(row.get("ok"), bool)
                and isinstance(row.get("detail"), str) and isinstance(row.get("shots", []), list)
                and all(isinstance(s, str) for s in row.get("shots", [])))
    return (label("app") and label("label") and number("p50_ms")
            and counts("cases", "placed", "misplaced", "unplaced", "exact", "refused",
                       "lost", "wrong", "broken"))


def report(name):
    if name.removesuffix(".json") not in requested:
        return None
    rows = load(out, name)
    if not isinstance(rows, list) or not rows or not all(valid(name, r) for r in rows):
        failures.append(f"{name} is missing, empty or invalid")
        return None
    if name in ("browsers.json", "e2e.json"):
        for app in ("Google Chrome", "Zen", "Safari"):
            if not any(r.get("app") == app for r in rows):
                failures.append(f"{name} has no results for {app}")
    return rows


requested = {name for name, _, _ in steps}
if not requested.intersection({"lab", "linux-lab"}):
    failures.append("no editor lab ran")


def fields(title, rows):
    lines.extend([f"## {title}", "",
                  "| app | field | placed | exact | refused | lost | WRONG | shown | ax lag |",
                  "|---|---|---|---|---|---|---|---|---|"])
    for r in rows:
        total = r.get("placed", 0) + r.get("misplaced", 0) + r.get("unplaced", 0)
        accepts = sum(r.get(k, 0) for k in ("exact", "refused", "lost", "wrong"))
        lines.append(
            f"| {r.get('app', '')} | {r['label']} | {r['placed']}/{total} | {r['exact']}/{accepts} "
            f"| {r['refused']} | {r.get('lost', 0)} | {r['wrong']} | {r['p50_ms']}ms | {r.get('ax_lag_p90_ms', 0)}ms |")
        where = f"{r.get('app', '')} {r['label']}".strip()
        for key, what in (("wrong", "wrong"), ("lost", "lost"), ("refused", "refused"),
                          ("unplaced", "unplaced underlines"), ("misplaced", "misplaced underlines"), ("broken", "cases that could not run")):
            if r.get(key, 0):
                failures.append(f"{where}: {r[key]} {what}")
        if not r["cases"] or accepts == 0 or total == 0:
            failures.append(f"{where}: missing accepts or placement results")
    lines.append("")

for name, title in (("lab.json", "Lab window (off screen)"), ("browsers.json", "Browsers")):
    rows = report(name)
    if rows:
        fields(title, rows)

def bench(name, title, gate):
    rows = report(name)
    if not rows:
        return
    prior = load(previous, name) if previous else None
    before = {r["route"]: r for r in prior if valid(name, r)} if isinstance(prior, list) else {}
    lines.extend([f"## {title}", "",
                  "| route | F0.5 | precision | exact | same | p95 | $/1k | spent | vs last F0.5 |",
                  "|---|---|---|---|---|---|---|---|---|"])
    for r in rows:
        spent = (r.get("cost_per_1k") or 0) / 1000 * r["cases"] * r["runs"]
        last = before.get(r["route"])
        delta = f"{r['f05'] - last['f05']:+.3f}" if last else "-"
        lines.append(
            f"| {r['route']} | {r['f05']:.3f} | {r['precision']:.2f} | {r['exact']*100:.0f}% "
            f"| {r['same']*100:.0f}% | {r['p95']:.1f}s | {r.get('cost_per_1k') or 0:.3f} | ${spent:.3f} | {delta} |")
        if gate:
            # A dropped call now and then is the network, and the app falls
            # back to Harper for it; more than 2% is a provider problem.
            if r["failed"] > 0.02 * r["cases"] * r["runs"]:
                failures.append(f"benchmark: {r['failed']} failed calls")
            if r["precision"] < 0.93:
                failures.append(f"benchmark: precision {r['precision']:.2f} under 0.93")
            if r["p95"] > 2.5:
                failures.append(f"benchmark: p95 {r['p95']:.1f}s over 2.5s")
            if last and r["f05"] < last["f05"] - 0.02:
                failures.append(f"benchmark: F0.5 fell {last['f05']:.3f} -> {r['f05']:.3f}")
    lines.append("")

bench("bench.json", "AI benchmark, the app's model", True)
bench("models.json", "AI candidates", False)

e2e = report("e2e.json")
if e2e:
    lines.extend(["## End to end, the real app", ""])
    for case in e2e:
        mark = "ok" if case["ok"] else "**failed**"
        lines.append(f"- {case['app']} · {case['name']}: {mark}. {case['detail']}")
        for shot in case.get("shots", []):
            lines.append(f"  - ![{os.path.basename(shot)}]({os.path.relpath(shot, out)})")
        if case["ok"] is not True:
            failures.append(f"end to end {case['app']} {case['name']}: {case['detail']}")
    lines.append("")

lines.insert(4, ("**Ready.** Every gate passed." if not failures else
                 "**Not ready.**\n\n" + "\n".join(f"- {f}" for f in failures)) + "\n")
with open(os.path.join(out, "report.md"), "w") as f:
    f.write("\n".join(lines))
print()
print("READY" if not failures else "NOT READY")
for f in failures:
    print(f"  - {f}")
print(f"report: {os.path.join(out, 'report.md')}")
sys.exit(1 if failures else 0)
