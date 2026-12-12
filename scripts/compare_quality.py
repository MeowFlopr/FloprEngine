"""Replay short-prompt trials and export a shuffled, version-free review set."""
import argparse
import copy
import hashlib
import json
from pathlib import Path
import random
import shutil
import subprocess
import tempfile

TASKS = {
    "arcade": "Сделай аркаду про ловлю звёзд",
    "choice": "Диалог с выбором у переправы",
    "workshop": "3D-мастерская по ремонту часов",
    "walk": "3D-прогулка с NPC у маяка",
    "menu": "Сделай главное меню для игры о почте",
    "puzzle": "Абстрактная головоломка с цветом",
}
SIZE = {"width": 640, "height": 360}


def save(path, data):
    path.write_text(json.dumps(data, ensure_ascii=False, indent=2), encoding="utf-8")


class MCP:
    def __init__(self, exe):
        self.process = subprocess.Popen([exe, "--headless"], stdin=subprocess.PIPE,
                                        stdout=subprocess.PIPE, text=True, encoding="utf-8")

    def call(self, name, args):
        message = {"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                   "params": {"name": name, "arguments": args}}
        self.process.stdin.write(json.dumps(message) + "\n")
        self.process.stdin.flush()
        result = json.loads(self.process.stdout.readline())["result"]
        text = result["content"][0]["text"]
        if result.get("isError"):
            raise RuntimeError(f"{name} {text}")
        return json.loads(text)

    def close(self):
        self.process.stdin.close()
        self.process.wait(timeout=20)


def verify(mcp, route, fps=60):
    args = copy.deepcopy(route)
    assert args["phases"] and not any("set_globals" in p for p in args["phases"])
    assert any(a["type"] not in ("no_error_logs", "exists") for p in args["phases"]
               for a in p.get("assertions", []))
    assert any(p.get("click_ui") or any(s.get("keys_down") or s.get("mouse_down")
                                        for s in p.get("steps", [])) for p in args["phases"])
    for p in args["phases"]:
        p.update(**SIZE, screenshot_on_failure=False, dt=1/fps)
        if fps == 30:
            for step in p.get("steps", [p]):
                frames = step.get("frames", 1)
                step["frames"] = (frames + 1) // 2
    args.update(**SIZE, dt=1/fps, allow_errors=False, restore_after=True)
    return mcp.call("verify_playtest", args)


def record(mcp, route, folder, prefix):
    phases, ends = [], []
    elapsed = 0
    for p in route["phases"]:
        clicks = p.get("click_ui", [])
        if isinstance(clicks, str):
            clicks = [clicks]
        for name in clicks:
            phases.append({"click_ui": name})
            elapsed += 2
        for step in p.get("steps", [{"frames": p.get("frames", 0)}]):
            left = step.get("frames", 1)
            while left:
                count = min(left, 6 - elapsed % 6)
                elapsed += count
                phases.append({"steps": [{**step, "frames": count}]})
                left -= count
                step = {}
                if elapsed % 6 == 0:
                    phases[-1]["capture_screenshot"] = True
        if not phases:
            phases.append({"frames": 0})
        phases[-1]["capture_screenshot"] = True
        ends.append(len(phases)-1)
    shots = []
    end_paths = []
    for i, p in enumerate(phases):
        if p.get("capture_screenshot"):
            path = folder / f"{prefix}_{len(shots):04d}.png"
            p.update(**SIZE, screenshot_path=str(path))
            shots.append((path, i in ends))
            if i in ends:
                end_paths.append(path)
    args = dict(**SIZE, phases=phases, dt=1/60, restore_after=True)
    result = mcp.call("verify_playtest", args)
    if not result["passed"] or not all(path.exists() for path, _ in shots):
        raise RuntimeError(f"Recording failed {result['failures']}")
    return shots, end_paths


def export(mcp, trial, folder, stem):
    with tempfile.TemporaryDirectory() as tmp:
        tmp = Path(tmp)
        shots, ends = record(mcp, trial["playtest"], tmp, "main")
        if "alternate" in trial:
            alt, other = record(mcp, trial["alternate"], tmp, "alt")
            shots.extend(alt)
            ends = ends[:1] + ends[-2:] + other[-1:]
        else:
            ends = [ends[0], ends[len(ends)//2], ends[-1]]
        for i, f in enumerate(ends):
            shutil.copyfile(f, tmp / f"end{i}.png")
        count = 0
        for shot, hold in shots:
            for _ in range(8 if hold else 1):
                shutil.copyfile(shot, tmp / f"{count:04d}.png")
                count += 1
        ff = ["ffmpeg", "-v", "error", "-y", "-threads", "2"]
        subprocess.run(ff + ["-framerate", "10", "-i", str(tmp / "%04d.png"),
                             "-c:v", "libx264", "-threads", "2", "-pix_fmt", "yuv420p",
                             "-crf", "18", str(folder / f"{stem}.mp4")], check=True)
        subprocess.run(ff + ["-i", str(tmp / "end%d.png"), "-vf", f"tile=1x{len(ends)}",
                             "-frames:v", "1", str(folder / f"{stem}.png")], check=True)
        return len(shots)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("arm", choices=("before", "after"))
    parser.add_argument("--root", type=Path, default=Path("target"))
    parser.add_argument("--exe", type=Path)
    parser.add_argument("--out", type=Path, default=Path("target/quality-comparison"))
    parser.add_argument("--checks-only", action="store_true")
    parser.add_argument("--seed", type=int, default=713221)
    options = parser.parse_args()
    root = options.root.resolve() / f"quality-{options.arm}"
    folder = options.out.resolve()
    blind = folder / "blind"
    blind.mkdir(parents=True, exist_ok=True)
    exe = (options.exe or root / "flopr_mcp.exe").resolve()
    order = [(task, n, arm) for task in TASKS for n in range(1, 4)
             for arm in ("before", "after")]
    random.Random(options.seed).shuffle(order)
    report = {"engine_sha256": hashlib.sha256(exe.read_bytes()).hexdigest(), "trials": {}}
    mcp = MCP(exe)
    try:
        for index, (task, n, arm) in enumerate(order, 1):
            if arm != options.arm:
                continue
            code = f"G{index:02}"
            project = root / "games" / f"{task}_{n}"
            trial = json.loads((project / "trial.json").read_text(encoding="utf-8-sig"))
            mcp.call("open_project", {"path": str(project)})
            row = {"project": project.name, "title": trial["title"]}
            report["trials"][code] = row
            row["playtest"] = verify(mcp, trial["playtest"])
            if task == "choice":
                row["alternate"] = verify(mcp, trial["alternate"])
            for key in ("playtest", "alternate"):
                if key in trial:
                    row[key + "_30"] = verify(mcp, trial[key], fps=30)
            restart = copy.deepcopy(trial["playtest"])
            restart["phases"].append({
                "name": "restart",
                "steps": [{"keys_down": ["r"], "frames": 2}, {"keys_up": ["r"], "frames": 30}],
                "assertions": [{"type": "scene_is", "path": "scenes/main.ron"},
                               {"type": "motion", "property": "scene_fade", "end": 0}],
            })
            for fps in (30, 60):
                row[f"restart_{fps}"] = verify(mcp, restart, fps)
            if task == "walk":
                for fps in (30, 60):
                    probe = {"phases": [dict(trial["playtest"]["phases"][1],
                                              assertions=[{"type": "motion", "property": "camera"},
                                                          {"type": "motion", "property": "pose",
                                                           "entity": "Pilot" if arm == "before" else "Keeper"}])]}
                    row[f"walk_motion_{fps}"] = verify(mcp, probe, fps)
            row["audit"] = mcp.call("audit_slop", SIZE)
            row["validation"] = mcp.call("validate_project", {})
            row["samples"] = 0
            if not options.checks_only:
                row["samples"] = export(mcp, trial, blind, code)
                save(blind / f"{code}.json", {"task": TASKS[task], "title": trial["title"]})
            save(folder / f"{arm}.json", report)
            print(code, project.name, row["playtest"]["status"], row["samples"], flush=True)
    finally:
        mcp.close()


if __name__ == "__main__":
    main()

