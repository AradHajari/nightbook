"""Writes sources.json: every dataset looked into, its revision and licence, and why it is used or not.

The decisions are ours and by hand; the rest comes from the Hub's lists saved in $STUDY/hub.
"""
import json, os
from pathlib import Path

HUB = Path(os.environ.get("STUDY", Path.home() / "dev/vixi-memory-study")) / "hub"
# "project" names the project where the logs give only a place such as Downloads and the dataset is about one project.
# "publisher" joins two exports of one person's work.
USED = {
    "A99311/my-dataclaw-data": {}, "AlinCiocan/fable-5-claude-code-traces": {}, "Becks723/codex-traces": {},
    "DedeProGames/claude-code-traces-pt-br": {}, "DedeProGames/codex-traces-pt-br": {}, "GazTrab/dataclaw-GazTrab": {},
    "JohnBeanerson/strudel-coder": {"project": "strudel-coder"}, "LarsEckart/approvaltests-java-sessions": {"project": "approvaltests-java"},
    "MRiabov/LongCAD-QA-agent-trajectories": {}, "MRiabov/placis-oncall-agent-traces": {}, "MRiabov/robot-cleaner-agent-trajectories": {},
    "Neurips-2026-MLIntern-Repro/agent-trace-missing-controls": {}, "Neurips-2026-MLIntern-Repro/trace-2611.13324-robust-fm-table1": {},
    "Ouzhang/codex-chat-history-redacted-20260808": {}, "Quaxicron/Fable-5-traces": {"publisher": "lane"},
    "armand0e/claude-fable-5-claude-code": {"publisher": "lane"}, "ROLEX014/my-personal-codex-data": {"publisher": "peteromallet"},
    "Ruo-ning/neurips26-repro-traces": {}, "T0X1N/neurips26-claude-code-traces": {}, "aaaaliou/pi-sessions-viewer": {}, "aaaaliou/pi-synthetic": {},
    "aadishvdotdev/sessions": {}, "abidlabs/gradio-pi-sessions": {}, "akenove/my-personal-codex-data": {}, "athenaresearch/dataclaw": {},
    "build-small-hackathon/1000-Rooms-traces": {}, "build-small-hackathon/kirana-detective-build-traces": {}, "cfahlgren1/pi-diff-review": {},
    "championswimmer/pi-coding-sessions": {}, "chans/neurips26-repro-traces": {}, "crispwisp/wisp-claude-code-sessions": {},
    "gutenbergpbc/john-masterclass-cc": {}, "jdsouza/council-of-chuckles-codex-traces": {}, "julien-c/pi-sessions": {},
    "kaofelix/video-scissors-sessions": {}, "michaelwaves/my-personal-codex-data": {}, "moikapy/0xKobolds": {},
    "mucahitrtn/repro-agent-traces-claude-codex": {}, "naazimsnh02/tutordesk-agent-traces": {}, "nixjoe/nes-cpu": {}, "nixjoe/new-cpu-260308": {},
    "nixjoe/new-cpu-260310": {}, "nmuendler/share-codex": {}, "parani01/dataclaw-parani01": {}, "peteromallet/my-dataclaw-data": {},
    "rgruchalski/combust-labs_pi-mono-docker": {"project": "combust-labs/pi-mono-docker"}, "segin/my-personal-codex-data": {},
    "sunsun123new/dataclaw-sunsun123new": {}, "tillg/dataclaw-tillg": {}, "trace-commons/agent-traces": {}, "vaynelee/dataclaw-vaynelee": {},
    "victor/car-game-pi-traces": {}, "woctordho/dataclaw": {}, "woctordho/dataclaw-windows": {}, "wop/my-personal-codex-data": {},
    "xhochy/conda-forge-agent-traces": {}, "xuechengjiang/my-personal-codex-data": {}, "zhiyaowang/dataclaw-zhiyaowang": {},
    "allallallal/gridcraft-omp-sessions": {"project": "gridcraft"}, "allallallal/alosslessdev-gridcraft-omp-sessions": {"project": "gridcraft"},
    "allallallal/alosslessdev-ilce-5000-research-omp-sessions": {"project": "ilce-5000-research"},
    "allallallal/alosslessdev-omp-archive-main-omp-sessions": {"project": "omp-archive"},
    "allallallal/ejrydhfs-j7elte-nura-parity-omp-sessions": {"project": "j7elte-nura-parity"},
    "allallallal/alosslessdev-omp-peak-gate-main-omp-sessions": {"project": "omp-peak-gate"},
}
# Folders that are the person's home, told by the name.
HOMES = {"zhiyaowang": ["wzy"]}
GATED = "asks readers to sign in and accept terms; left alone"
COPY = "a copy of another dataset"
TESTS = "runs of a benchmark, an evaluation or an experiment, not a person's project"
BULK = "sessions generated in bulk from scripted prompts"
PLACE = "does not say which project a session belongs to"
RECALL = "in recall-eval, or sessions on a project that is"
NOT_USED = {
    "SALT-NLP/SWE-chat": GATED, "cfahlgren1/SWE-chat": "a copy of SWE-chat, whose authors ask readers to accept terms; left alone",
    "badlogicgames/pi-mono": RECALL, "aaaaliou/pi-mono": RECALL, "armand0e/badlogicgames-pi-mono-opus-filtered": RECALL, "woxQAQ/pi-web": RECALL,
    "huggingface/funes-memory": RECALL, "thomasmustier/*": RECALL,
    "peteromallet/dataclaw-peteromallet": "an early export without tool output", "peteromallet/my-personal-codex-data": "sessions also in my-dataclaw-data",
    "misterkerns/my-personal-claude-code-data": COPY, "Quaxicron/dataclaw-zhiyaowang": COPY, "lhoestq/tmp-dataclaw": COPY, "cfahlgren1/Fable-5-traces": COPY,
    "MaxDevv/real-pi-coding-agent-traces-sessions": COPY, "owenqwenllmwine/bigpi-1": COPY, "owenqwenllmwine/fable-5-pi": COPY, "beomi/agent-traces": COPY,
    "MRiabov/dataclaw-march-26": "scrubbing replaced characters inside words throughout",
    "Infatoshi/kernelbench-*": TESTS, "dacorvo/*": TESTS, "davidkling/*": TESTS, "clem/hf-coding-tools-traces": TESTS, "evalstate/*": TESTS, "jedisct1/security-audits": TESTS,
    "jedisct1/agent-traces-flashmania": TESTS, "olaservo/*": TESTS, "mlx-community/optiq-*": TESTS, "lockoutgate/3model-mainnet-traces": TESTS, "alvarobartt/hf-mem-traces": TESTS,
    "open-index/tomo-traces": TESTS, "sandeshrajx/pptxgenjs-pi-traces": TESTS, "kaupane/AstroAgentBench-Traces": TESTS, "HuggingFaceSwarms/pybot-traces": TESTS,
    "julien-c/synthtraces": BULK, "TeichAI/*": BULK, "AletheiaResearch/*": BULK, "armand0e/gpt-5.5-agent": BULK, "armand0e/teich-test-v1": BULK,
    "choucsan/mimo-claude-code-traces-1k": BULK, "greghavens/*": BULK, "open-athena/*": BULK, "open-thoughts/AgentTrove": BULK,
    "clem/ml-intern-sessions": PLACE, "merve/ml-intern-sessions": PLACE, "lewtun/ml-intern-sessions": PLACE, "Mike0021/codex-sessions": PLACE,
    "AlexLi31415/coding-sessions": PLACE, "RangaPrasath/coding-sessions": PLACE, "TryDotAtwo/codex-working-chats-2026-10-12": PLACE, "allallallal/omp-archive-sessions": PLACE,
    "nlile/misc-merged-claude-code-traces-v1": PLACE,
    "risenlab/agentlogs": "GitHub Copilot's work on pull requests, 65 GB; not read", "OpenTraces/opentraces-devtime": "another format; not read",
    "Jayfarei/test3": "another format; not read", "vinhnx90/vtcode-sessions": "another format; not read",
}

if __name__ == "__main__":
    known = {r["id"]: r for r in map(json.loads, open(HUB / "others.jsonl"))}
    every, scan = json.load(open(HUB / "all.json")), {r["id"]: r for r in map(json.loads, open(HUB / "scan.jsonl"))}
    taken = {}
    for log in HUB.glob("get*.log"):
        taken |= {r[0]: r[1] for line in open(log) if line.startswith("[") for r in [json.loads(line)]}
    rows = []
    for name, more in USED.items():
        parquet = scan.get(name, {}).get("parquet")
        licence = (every[name].get("cardData") or {}).get("license")
        rows.append({"dataset": name, "used": True, "revision": parquet or taken.get(name) or known[name]["sha"], **({"branch": "refs/convert/parquet"} if parquet else {}),
                     "licence": licence or "none stated", **more})
    rows += [{"dataset": name, "used": False, "reason": why} for name, why in NOT_USED.items()]
    (Path(__file__).parent / "sources.json").write_text("[\n" + ",\n".join(json.dumps(r, ensure_ascii=False) for r in rows) + "\n]\n")
    print(len(USED), "used,", len(NOT_USED), "not")
