from __future__ import annotations

import argparse
import ast
import base64
import copy
import json
import math
import os
import re
import subprocess
import threading
import time
import uuid
import urllib.error
import urllib.request
import webbrowser
from datetime import datetime
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

ROOT = Path.home() / "AppData" / "Local" / "HyperBridge" / "OmniRig" / "KiCad-AI-Rig"
CONFIG = json.loads((ROOT / "config.json").read_text(encoding="utf-8-sig"))
PROJECTS = Path(CONFIG["projects"])
MODEL = CONFIG.get("model", "qwen3:8b")
KICAD = Path(CONFIG["kicad"])
OLLAMA = Path(CONFIG.get("ollama", Path.home() / "AppData" / "Local" / "Programs" / "Ollama" / "ollama.exe"))
LOCK = threading.Lock()
NO_CONSOLE = getattr(subprocess, "CREATE_NO_WINDOW", 0)

def hidden_run(args, **kwargs):
    kwargs.setdefault("creationflags", NO_CONSOLE)
    return subprocess.run(args, **kwargs)

HTML = r'''<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>KiCad AI Rig (8B)</title><style>
*{box-sizing:border-box}html,body{height:100%;overflow:hidden}body{margin:0;background:#07111f;color:#eef8ff;font:15px system-ui,sans-serif}header{height:68px;padding:0 20px;display:flex;align-items:center;justify-content:space-between;border-bottom:1px solid #233c51;background:#0a1725}h1{margin:0;font-size:24px}.grid{height:calc(100vh - 68px);min-height:0;display:grid;grid-template-columns:minmax(340px,38%) 1fr;gap:10px;padding:10px}.card{min-height:0;background:#0c1b2b;border:1px solid #29465d;border-radius:15px;padding:14px;overflow:hidden}.controls{display:flex;flex-direction:column}.field{margin-bottom:8px}label{display:block;color:#8de5ef;font-size:11px;font-weight:800;letter-spacing:.08em;text-transform:uppercase;margin-bottom:5px}input,textarea,select{width:100%;background:#06121e;color:#fff;border:1px solid #365770;border-radius:9px;padding:9px;font:inherit}.row{display:flex;gap:8px}.row>*{flex:1}button{min-height:39px;border:0;border-radius:9px;padding:0 13px;background:linear-gradient(135deg,#55d8ec,#75efb2);color:#06131c;font-weight:850;cursor:pointer}button.secondary{background:#152d42;color:#d9f8ff;border:1px solid #365973}button:disabled{opacity:.45;cursor:wait}.status{min-height:20px;margin:7px 0 0;color:#a9c5d6}.pill{padding:7px 10px;border-radius:20px;background:#142b3e;color:#8ce7ef}.chat-settings{flex:0 0 auto}.chat-history{flex:1;min-height:100px;overflow:auto;margin:2px 0 10px;padding:8px;background:#071522;border:1px solid #203b50;border-radius:11px;display:flex;flex-direction:column;gap:8px}.message{max-width:88%;padding:9px 11px;border-radius:12px;white-space:pre-wrap;word-break:break-word}.message.user{align-self:flex-end;background:#24647b;color:#f4fdff;border-bottom-right-radius:4px}.message.assistant{align-self:flex-start;background:#142d40;color:#cae5ef;border-bottom-left-radius:4px}.chat-empty{margin:auto;color:#66869a;text-align:center}.composer{flex:0 0 auto}.composer textarea{height:72px;resize:none}.composer .row{margin-top:7px}.drawing{height:calc(100% - 82px);min-height:0;display:flex;align-items:center;justify-content:center;background:#f8fbfd;border-radius:11px;overflow:hidden}.drawing img{width:100%;height:100%;object-fit:contain}.empty{text-align:center;color:#638096;max-width:360px}.report{margin:7px 0}.report summary{cursor:pointer;color:#8de5ef;font-weight:750}.report pre{position:absolute;z-index:5;right:18px;bottom:62px;width:min(720px,55vw);height:min(230px,32vh);margin:0;white-space:pre-wrap;word-break:break-word;background:#050e18;border:1px solid #365973;border-radius:10px;padding:12px;color:#cde7f5;overflow:auto;box-shadow:0 18px 50px #000b}@media(max-height:720px){header{height:58px}.grid{height:calc(100vh - 58px);padding:7px}.card{padding:10px}.composer textarea{height:58px}.field{margin-bottom:6px}.status{font-size:12px}}
</style></head><body><header><h1>KiCad AI Rig (8B)</h1><div class="pill">KiCad + SKiDL + Qwen3 8B</div></header><main class="grid"><section class="card controls"><div class="chat-settings"><div class="field"><label>Project name</label><input id="name" value="New Board"></div><div class="row"><div class="field"><label>Board layers</label><select id="layers"><option>2</option><option>4</option><option>6</option></select></div><div class="field"><label>Maximum size</label><input id="size" placeholder="100 x 70 mm"></div></div></div><div class="chat-history" id="chatHistory"><div class="chat-empty">Describe your board below. Your prompts will stay here as the design evolves.</div></div><div class="composer"><textarea id="requirements" autofocus placeholder="Type a board request or a follow-up change..."></textarea><div class="row"><button id="plan">Send</button><button class="secondary" id="build" disabled>Refresh drawing</button></div><p class="status" id="status">Ready.</p></div></section><section class="card"><label>KiCad drawing</label><div class="drawing" id="drawing"><div class="empty">Your generated KiCad drawing will appear here.</div></div><details class="report"><summary>Design report and electrical checks</summary><pre id="output">No design has been generated.</pre></details><div class="row"><button class="secondary" id="folder" disabled>Open project folder</button><button class="secondary" id="kicad" disabled>Open in KiCad</button></div></section></main><script>
let project='';const $=id=>document.getElementById(id);async function post(path,body){const r=await fetch(path,{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(body)});const j=await r.json();if(!r.ok)throw Error(j.error||'Request failed');return j}function busy(on,text){$('plan').disabled=on;$('build').disabled=on||!project;$('status').textContent=text}function showBuild(j){$('output').textContent=j.output;if(j.preview){$('drawing').innerHTML='<img alt="Generated KiCad drawing">';$('drawing').querySelector('img').src=j.preview}else{$('drawing').innerHTML='<div class="empty">The design could not be drawn yet. Open the report below for the exact electrical or source error.</div>'}}function addMessage(text,role='user'){if(!text)return;let empty=$('chatHistory').querySelector('.chat-empty');if(empty)empty.remove();let item=document.createElement('div');item.className='message '+role;item.textContent=text;$('chatHistory').appendChild(item);$('chatHistory').scrollTop=$('chatHistory').scrollHeight}
$('plan').onclick=async()=>{const prompt=$('requirements').value.trim();if(!prompt){$('status').textContent='Type a board request first.';return}addMessage(prompt);$('requirements').value='';try{busy(true,project?'Updating the current board...':'Designing the board...');let j=await post('/api/design',{name:$('name').value,requirements:prompt,layers:$('layers').value,size:$('size').value,project});project=j.project;$('output').textContent=j.output;$('folder').disabled=false;$('kicad').disabled=false;$('status').textContent='Creating the KiCad drawing and running electrical checks...';let built=await post('/api/build',{project});showBuild(built);addMessage(built.ok?'The drawing was updated.':'The design needs correction; review the electrical report.','assistant');busy(false,built.ok?'Drawing complete.':'The draft needs correction; open the report below.')}catch(e){addMessage(e.message,'assistant');busy(false,e.message)}};
$('build').onclick=async()=>{try{busy(true,'Refreshing the KiCad drawing and electrical checks...');let j=await post('/api/build',{project});showBuild(j);busy(false,j.ok?'Drawing refreshed.':'The draft needs correction; open the report below.')}catch(e){busy(false,e.message)}};
$('folder').onclick=()=>post('/api/open',{project,target:'folder'}).catch(e=>$('status').textContent=e.message);$('kicad').onclick=()=>{if(!project)return;$('status').textContent='Opening the schematic in KiCad...';window.location.href='hyperbridge-kicad://open/'+encodeURIComponent(project)};
(async()=>{try{let r=await fetch('/api/latest');let j=await r.json();if(!j.project)return;project=j.project;$('name').value=j.name||$('name').value;(j.history||[]).forEach(text=>addMessage(text));$('folder').disabled=false;$('kicad').disabled=false;busy(true,'Loading the latest KiCad drawing...');let built=await post('/api/build',{project});showBuild(built);busy(false,built.ok?'Latest drawing loaded.':'The latest draft needs correction; open the report below.')}catch(e){$('status').textContent=e.message}})();
</script></body></html>'''

SYSTEM = '''You are a cautious senior electronics engineer assisting with a KiCad project. Return exactly two sections:
=== REVIEW ===
A concise architecture, assumptions, power budget, interface notes, preliminary BOM with exact candidate parts, safety/PCB constraints, and a numbered human verification checklist. Never claim the design is fabrication-ready.
=== SKIDL ===
A complete Python SKiDL program targeting KiCad 10. The only permitted import is exactly: from skidl import Part, Net, ERC, generate_schematic, KICAD10, set_default_tool. Call set_default_tool(KICAD10). Create every component with Part(library, symbol, value=...) using installed KiCad symbols, create named nets with Net('name'), and connect pins using net += part[pin]. Finish with ERC() and generate_schematic(tool=KICAD10, file_='design', auto_stub=True). Never invent classes or import names such as Board, NetPoint, Resistor, Via, PCB, or Pin. Do not attempt PCB geometry or placement in SKiDL. Use clear net names, explicit values, and footprints only where confidently known. Do not use os, subprocess, network, eval, exec, file deletion, or shell commands. If requirements are insufficient, create a conservative connector-and-status-LED draft and clearly list unresolved decisions in REVIEW.'''

def safe_name(value: str) -> str:
    value = re.sub(r"[^A-Za-z0-9 _.-]+", "", value).strip(" .")[:80]
    return value or "New Board"

def prompt_history(folder: Path) -> list[str]:
    requirements = folder / "requirements.txt"
    if not requirements.exists():
        return []
    blocks = re.split(r"\n\s*FOLLOW-UP:\s*\n", requirements.read_text(encoding="utf-8-sig"))
    history = []
    for block in blocks:
        lines = [line.strip() for line in block.splitlines()]
        prompt = "\n".join(
            line for line in lines
            if line and not re.match(r"^(?:Project|Layers|Maximum size):", line, re.IGNORECASE)
        ).strip()
        if prompt:
            history.append(prompt)
    return history

def physical_board_spec(requirements: str, maximum_size: str):
    text = f"{requirements} {maximum_size}".lower().replace("inches", "in").replace("inch", "in")
    dimensions = re.search(r"(\d+(?:\.\d+)?)\s*(?:\"|in|mm)?\s*[x×]\s*(\d+(?:\.\d+)?)\s*(\"|in|mm)?", text)
    traces = re.search(r"(\d+)\s+(?:straight\s+)?trac(?:e|er)s?", text)
    holes = re.search(r"(\d+)\s+(?:mounting\s+)?holes?", text)
    geometry_words = re.search(r"\b(?:pcb|board outline|mounting hole|straight trace|copper trace|tracers?)\b", text)
    if not geometry_words or not (dimensions or traces or holes):
        return None
    if dimensions:
        width, height = float(dimensions.group(1)), float(dimensions.group(2))
        unit = dimensions.group(3) or ('in' if '"' in dimensions.group(0) or ' in' in dimensions.group(0) else 'mm')
        if unit != "mm": width *= 25.4; height *= 25.4
    else:
        width = height = 100.0
    return {
        "width_mm": max(20.0, min(width, 600.0)),
        "height_mm": max(20.0, min(height, 600.0)),
        "trace_count": max(1, min(int(traces.group(1)) if traces else 1, 128)),
        "hole_count": max(0, min(int(holes.group(1)) if holes else 0, 16)),
        "trace_width_mm": 0.5,
        "hole_diameter_mm": 3.2,
        "trace_span_factor": 1.0,
        "components": [],
    }

def update_physical_board_spec(spec: dict, requirements: str):
    updated = copy.deepcopy(spec)
    text = requirements.lower()
    trace_count = re.search(r"(\d+)\s+(?:straight\s+)?trac(?:e|er)s?", text)
    hole_count = re.search(r"(\d+)\s+(?:mounting\s+)?holes?", text)
    trace_width = re.search(r"(?:trace|tracer)\s+width\s+(?:of\s+)?(\d+(?:\.\d+)?)\s*(mm|mil|in|\")?", text)
    if trace_count: updated["trace_count"] = max(1, min(int(trace_count.group(1)), 128))
    if hole_count: updated["hole_count"] = max(0, min(int(hole_count.group(1)), 16))
    if trace_width:
        value, unit = float(trace_width.group(1)), trace_width.group(2) or "mm"
        if unit == "mil": value *= 0.0254
        elif unit in {"in", '"'}: value *= 25.4
        updated["trace_width_mm"] = max(0.1, min(value, 10.0))
    if re.search(r"(?:half|1\s*/\s*2).*?(?:distance|spacing)|(?:distance|spacing).*?(?:half|1\s*/\s*2)", text):
        updated["trace_span_factor"] = max(0.1, float(updated.get("trace_span_factor", 1.0)) * 0.5)
    elif re.search(r"(?:twice|double).*?(?:distance|spacing)|(?:distance|spacing).*?(?:twice|double)", text):
        updated["trace_span_factor"] = min(1.0, float(updated.get("trace_span_factor", 1.0)) * 2.0)
    if re.search(r"\bpci(?:e| express)\b", text):
        width_match = re.search(r"\bx\s*(1|4|8|16)\b", text)
        lanes = int(width_match.group(1)) if width_match else 16
        existing = next((item for item in updated.get("components", []) if item.get("type") == "pcie_slot"), {})
        components = [item for item in updated.get("components", []) if item.get("type") != "pcie_slot"]
        components.append({
            "type": "pcie_slot", "lanes": lanes, "position": "center", "provisional": True,
            "rotation_degrees": int(existing.get("rotation_degrees", 0)) % 360,
        })
        updated["components"] = components
    rotation = re.search(r"\b(?:rotate|turn|orient)\b[^.\n]*?(-?\d+(?:\.\d+)?)\s*(?:degrees?|deg|°)", text)
    if rotation:
        degrees = float(rotation.group(1))
        if re.search(r"counter\s*-?clockwise|anticlockwise", text):
            degrees = -abs(degrees)
        elif "clockwise" in text:
            degrees = abs(degrees)
        components = [dict(item) for item in updated.get("components", [])]
        target = next((item for item in components if item.get("type") == "pcie_slot"), None)
        if target:
            # Treat an explicit angle as the requested orientation. Repeating the
            # same chat instruction remains idempotent instead of rotating again.
            target["rotation_degrees"] = int(round(degrees)) % 360
            updated["components"] = components
    connection = re.search(
        r"\bconnect\b[^.\n]*?\b(?:traces?|tracers?)\b[^.\n]*?\b(?:first\s+)?(\d+)\s+(?:conductors?|contacts?|pins?|pads?)\b[^.\n]*?\b(?:pci(?:e| express))\b",
        text,
    )
    if not connection:
        connection = re.search(
            r"\bconnect\b[^.\n]*?\b(?:pci(?:e| express))\b[^.\n]*?\b(?:first\s+)?(\d+)\s+(?:conductors?|contacts?|pins?|pads?)\b",
            text,
        )
    if connection:
        requested = max(1, int(connection.group(1)))
        components = [dict(item) for item in updated.get("components", [])]
        target = next((item for item in components if item.get("type") == "pcie_slot"), None)
        if not target:
            raise RuntimeError("Add the PCIe slot before asking HyperBridge to connect traces to its contacts.")
        available_per_side = {1: 18, 4: 32, 8: 49, 16: 82}.get(int(target.get("lanes", 16)), 82)
        count = min(requested, int(updated.get("trace_count", requested)), available_per_side)
        side = "B" if re.search(r"\b(?:second|other|back|side\s*b|b\s*side)\b", text) else "A"
        target["trace_connection"] = {"side": side, "count": count, "first_pad": 1}
        updated["components"] = components
    return updated

def recognized_physical_edit(requirements: str) -> bool:
    text = requirements.lower()
    patterns = (
        r"\b(?:rotate|turn|orient)\b[^.\n]*?\d+(?:\.\d+)?\s*(?:degrees?|deg|°)",
        r"\bconnect\b[^.\n]*?\b(?:traces?|tracers?)\b[^.\n]*?\b(?:conductors?|contacts?|pins?|pads?)\b",
        r"\b(?:pci(?:e| express))\b",
        r"\b\d+\s+(?:straight\s+)?trac(?:e|er)s?\b",
        r"\b\d+\s+(?:mounting\s+)?holes?\b",
        r"\b(?:trace|tracer)\s+width\b",
        r"(?:half|1\s*/\s*2|twice|double).*?(?:distance|spacing)|(?:distance|spacing).*?(?:half|1\s*/\s*2|twice|double)",
    )
    return any(re.search(pattern, text) for pattern in patterns)

def make_geometry_board(folder: Path, spec: dict):
    width, height = spec["width_mm"], spec["height_mm"]
    margin = max(4.0, min(width, height) * 0.06)
    uid = lambda: str(uuid.uuid4())
    lines = ['(kicad_pcb (version 20240108) (generator pcbnew)', '  (general (thickness 1.6))', '  (paper "A4")',
             '  (layers (0 "F.Cu" signal) (31 "B.Cu" signal) (36 "B.SilkS" user "b.silkscreen") (37 "F.SilkS" user "f.silkscreen") (44 "Edge.Cuts" user))',
             '  (setup (pad_to_mask_clearance 0))', '  (net 0 "")',
             f'  (gr_rect (start 0 0) (end {width:.3f} {height:.3f}) (stroke (width 0.3) (type default)) (fill none) (layer "Edge.Cuts") (uuid {uid()}))']
    count = spec["trace_count"]
    usable_span = (height - 2 * margin) * float(spec.get("trace_span_factor", 1.0))
    span_start = (height - usable_span) / 2
    for index in range(count):
        lines.append(f'  (net {index + 1} "TRACE_{index + 1:02d}")')
    lines += ['  (footprint "HyperBridge:Trace_Terminals_Left" (layer "F.Cu") (at 0 0)', '    (attr through_hole)']
    for index in range(count):
        y = span_start + usable_span * ((index + 1) / (count + 1))
        lines.append(f'    (pad "{index + 1}" thru_hole circle (at {margin:.3f} {y:.3f}) (size 2 2) (drill 1) (layers "*.Cu" "*.Mask") (net {index + 1} "TRACE_{index + 1:02d}") (uuid {uid()}))')
    lines += ['  )', '  (footprint "HyperBridge:Trace_Terminals_Right" (layer "F.Cu") (at 0 0)', '    (attr through_hole)']
    for index in range(count):
        y = span_start + usable_span * ((index + 1) / (count + 1))
        lines.append(f'    (pad "{index + 1}" thru_hole circle (at {width-margin:.3f} {y:.3f}) (size 2 2) (drill 1) (layers "*.Cu" "*.Mask") (net {index + 1} "TRACE_{index + 1:02d}") (uuid {uid()}))')
    lines.append('  )')
    connected_trace_indexes = set()
    for component in spec.get("components", []):
        if component.get("type") != "pcie_slot":
            continue
        lanes = int(component.get("lanes", 16))
        contacts = {1: 36, 4: 64, 8: 98, 16: 164}.get(lanes, 164)
        length = {1: 25.0, 4: 39.0, 8: 56.0, 16: 89.0}.get(lanes, 89.0)
        cx, cy = width / 2, height / 2
        rotation = int(component.get("rotation_degrees", 0)) % 360
        pitch = length / ((contacts // 2) + 1)
        start_x = -length / 2 + pitch
        lines += [f'  (footprint "HyperBridge:PCIe_x{lanes}_Slot_Provisional" (layer "F.Cu") (at {cx:.3f} {cy:.3f} {rotation})',
                  '    (attr board_only exclude_from_pos_files exclude_from_bom)',
                  f'    (fp_rect (start {-length/2:.3f} -5.000) (end {length/2:.3f} 5.000) (stroke (width 0.5) (type default)) (fill none) (layer "F.SilkS") (uuid {uid()}))',
                  f'    (fp_text reference "J_PCIE" (at 0 -7) (layer "F.SilkS") (uuid {uid()}) (effects (font (size 1.5 1.5) (thickness 0.25))))',
                  f'    (fp_text value "PCIe x{lanes} SLOT - SELECT CONNECTOR MPN" (at 0 7) (layer "F.Fab") (uuid {uid()}) (effects (font (size 1 1) (thickness 0.15))))']
        for side in range(2):
            pad_y = -3.8 if side == 0 else 3.8
            for pin in range(contacts // 2):
                pad_x = start_x + pin * pitch
                number = pin + 1 + side * (contacts // 2)
                connection = component.get("trace_connection", {})
                connected_side = 0 if connection.get("side", "A") == "A" else 1
                first_pad = int(connection.get("first_pad", 1))
                connected_pin = pin - (first_pad - 1)
                net_clause = ""
                if side == connected_side and 0 <= connected_pin < min(int(connection.get("count", 0)), count):
                    net_number = connected_pin + 1
                    net_clause = f' (net {net_number} "TRACE_{net_number:02d}")'
                    connected_trace_indexes.add(connected_pin)
                lines.append(f'    (pad "{number}" smd roundrect (at {pad_x:.3f} {pad_y:.3f}) (size 0.55 2.2) (layers "F.Cu" "F.Paste" "F.Mask"){net_clause} (roundrect_rratio 0.2) (uuid {uid()}))')
        lines.append('  )')
        connection = component.get("trace_connection", {})
        connected_side = 0 if connection.get("side", "A") == "A" else 1
        local_y = -3.8 if connected_side == 0 else 3.8
        radians = rotation * 3.141592653589793 / 180.0
        for trace_index in sorted(connected_trace_indexes):
            local_x = start_x + (trace_index + int(connection.get("first_pad", 1)) - 1) * pitch
            pad_x = cx + local_x * math.cos(radians) - local_y * math.sin(radians)
            pad_y = cy + local_x * math.sin(radians) + local_y * math.cos(radians)
            terminal_y = span_start + usable_span * ((trace_index + 1) / (count + 1))
            lines.append(f'  (segment (start {margin:.3f} {terminal_y:.3f}) (end {pad_x:.3f} {pad_y:.3f}) (width {spec["trace_width_mm"]:.3f}) (layer "F.Cu") (net {trace_index + 1}) (uuid {uid()}))')
    for index in range(count):
        if index in connected_trace_indexes:
            continue
        y = span_start + usable_span * ((index + 1) / (count + 1))
        lines.append(f'  (segment (start {margin:.3f} {y:.3f}) (end {width-margin:.3f} {y:.3f}) (width {spec["trace_width_mm"]:.3f}) (layer "F.Cu") (net {index + 1}) (uuid {uid()}))')
    corners = [(margin, margin), (width-margin, margin), (width-margin, height-margin), (margin, height-margin)]
    for index in range(spec["hole_count"]):
        x, y = corners[index % 4]
        if index >= 4:
            ring = index // 4
            x = margin + (width - 2 * margin) * (((index % 4) + 1) / 5)
            y = margin if ring % 2 == 0 else height - margin
        diameter = spec["hole_diameter_mm"]
        lines += [f'  (footprint "MountingHole:MountingHole_{diameter:.1f}mm" (layer "F.Cu") (at {x:.3f} {y:.3f})',
                  '    (attr exclude_from_pos_files exclude_from_bom)',
                  f'    (fp_circle (center 0 0) (end {diameter/2+0.5:.3f} 0) (stroke (width 0.3) (type default)) (fill none) (layer "F.SilkS") (uuid {uid()}))',
                  f'    (pad "" np_thru_hole circle (at 0 0) (size {diameter:.3f} {diameter:.3f}) (drill {diameter:.3f}) (layers "*.Cu" "*.Mask") (uuid {uid()}))', '  )']
    lines.append(')')
    (folder / "design.kicad_pcb").write_text("\n".join(lines) + "\n", encoding="utf-8")
    (folder / "board-spec.json").write_text(json.dumps(spec, indent=2), encoding="utf-8")

def ollama(prompt: str) -> str:
    payload = json.dumps({"model": MODEL, "stream": False, "prompt": SYSTEM + "\n\nUSER REQUIREMENTS:\n" + prompt}).encode()
    def request():
        req = urllib.request.Request("http://127.0.0.1:11434/api/generate", data=payload, headers={"Content-Type": "application/json"})
        with urllib.request.urlopen(req, timeout=900) as response:
            return json.loads(response.read())["response"]
    try:
        return request()
    except urllib.error.URLError:
        if not OLLAMA.is_file():
            raise RuntimeError("Ollama is missing. Repair KiCad AI Rig (8B) from OmniRig.")
        flags = getattr(subprocess, "CREATE_NO_WINDOW", 0) | getattr(subprocess, "DETACHED_PROCESS", 0)
        subprocess.Popen([str(OLLAMA), "serve"], cwd=OLLAMA.parent, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, creationflags=flags)
        for _ in range(30):
            time.sleep(0.5)
            try:
                return request()
            except urllib.error.URLError:
                continue
        raise RuntimeError("The local Ollama service could not restart. Repair KiCad AI Rig (8B) from OmniRig.")

def extract_code(text: str) -> str:
    match = re.search(r"=== SKIDL ===\s*(?:```(?:python)?\s*)?(.*?)(?:```)?\s*$", text, re.S | re.I)
    if not match:
        fences = re.findall(r"```(?:python)?\s*(.*?)```", text, re.S | re.I)
        code = next((item.strip() for item in fences if re.search(r"\b(?:from\s+skidl|import\s+skidl)\b", item)), "")
        if not code:
            start = re.search(r"(?m)^\s*(?:from\s+skidl\b|import\s+skidl\b)", text)
            code = text[start.start():].strip() if start else ""
        if not code:
            raise RuntimeError("The AI response did not contain a usable SKiDL program.")
    else:
        code = match.group(1).strip()
    forbidden = re.compile(r"\b(?:subprocess|os\.|shutil|socket|requests|urllib|eval\s*\(|exec\s*\(|open\s*\(|__import__)\b")
    if forbidden.search(code):
        raise RuntimeError("The generated draft requested unsafe file or process access, so it was not saved as executable design code.")
    try:
        tree = ast.parse(code)
    except SyntaxError as exc:
        raise RuntimeError(f"The AI produced invalid Python at line {exc.lineno}; refine the request and generate a new draft.") from exc
    for node in ast.walk(tree):
        if isinstance(node, ast.Import) and any(not item.name.startswith("skidl") for item in node.names):
            raise RuntimeError("The design draft imported a library outside SKiDL, so HyperBridge blocked it.")
        if isinstance(node, ast.ImportFrom) and not (node.module or "").startswith("skidl"):
            raise RuntimeError("The design draft imported a library outside SKiDL, so HyperBridge blocked it.")
        if isinstance(node, ast.Attribute) and node.attr.startswith("__"):
            raise RuntimeError("The design draft used an unsafe Python attribute, so HyperBridge blocked it.")
        if isinstance(node, ast.Call) and isinstance(node.func, ast.Name) and node.func.id in {"eval", "exec", "open", "compile", "input", "breakpoint"}:
            raise RuntimeError("The design draft requested unsafe Python execution, so HyperBridge blocked it.")
    return code + "\n"

class Handler(BaseHTTPRequestHandler):
    def log_message(self, *_): pass
    def send_json(self, status, value):
        data = json.dumps(value).encode(); self.send_response(status); self.send_header("Content-Type", "application/json"); self.send_header("Content-Length", str(len(data))); self.end_headers(); self.wfile.write(data)
    def do_GET(self):
        if self.path == "/health": return self.send_json(200, {"ok": True})
        if self.path == "/api/latest":
            projects = sorted((item for item in PROJECTS.iterdir() if item.is_dir()), key=lambda item: item.stat().st_mtime, reverse=True)
            latest = next((item for item in projects if (item / "board-spec.json").exists() or (item / "design.py").exists()), None)
            return self.send_json(200, {
                "project": latest.name,
                "name": re.sub(r"\s+\d{8}-\d{6}$", "", latest.name),
                "history": prompt_history(latest),
            } if latest else {"project": "", "history": []})
        data = HTML.encode(); self.send_response(200); self.send_header("Content-Type", "text/html; charset=utf-8"); self.send_header("Content-Length", str(len(data))); self.end_headers(); self.wfile.write(data)
    def do_POST(self):
        try:
            body = json.loads(self.rfile.read(int(self.headers.get("Content-Length", "0"))) or b"{}")
            if self.path == "/api/design": return self.design(body)
            if self.path == "/api/build": return self.build(body)
            if self.path == "/api/open": return self.open_target(body)
            self.send_json(404, {"error": "Not found"})
        except Exception as exc: self.send_json(400, {"error": str(exc)})
    def design(self, body):
        requirements = str(body.get("requirements", "")).strip()
        if len(requirements) < 20: raise RuntimeError("Describe the board in more detail before generating a design.")
        current_project = str(body.get("project", "")).strip()
        current_folder = self.project(current_project) if current_project else None
        current_spec_file = current_folder / "board-spec.json" if current_folder else None
        current_spec = json.loads(current_spec_file.read_text(encoding="utf-8")) if current_spec_file and current_spec_file.exists() else None
        name = safe_name(str(body.get("name", ""))); stamp = datetime.now().strftime("%Y%m%d-%H%M%S")
        folder = current_folder if current_spec else PROJECTS / f"{name} {stamp}"
        folder.mkdir(parents=True, exist_ok=True)
        prompt = f"Project: {name}\nLayers: {body.get('layers','2')}\nMaximum size: {body.get('size') or 'not specified'}\n{requirements}"
        board_spec = update_physical_board_spec(current_spec, requirements) if current_spec else physical_board_spec(requirements, str(body.get("size") or ""))
        if board_spec:
            if current_spec and board_spec == current_spec:
                if recognized_physical_edit(requirements):
                    no_change = "This instruction is already applied to the current board; no additional geometry needed to change."
                else:
                    raise RuntimeError("That instruction did not change the board because this editor does not yet recognize the requested operation. Be specific about the component and action; HyperBridge will not falsely report an unchanged board as completed.")
            else:
                no_change = ""
            make_geometry_board(folder, board_spec)
            component_details = []
            for item in board_spec.get("components", []):
                if item.get("type") != "pcie_slot":
                    continue
                detail = f'PCIe x{item.get("lanes", 16)} centered provisional slot, rotated {item.get("rotation_degrees", 0)} degrees'
                connection = item.get("trace_connection")
                if connection:
                    detail += f', TRACE_01 through TRACE_{connection["count"]:02d} connected to the first {connection["count"]} contacts on side {connection["side"]}'
                component_details.append(detail)
            review = f'''PHYSICAL PCB GEOMETRY
Board: {board_spec["width_mm"]:.2f} x {board_spec["height_mm"]:.2f} mm
Layers: {body.get('layers','2')}
Straight F.Cu traces: {board_spec["trace_count"]}
Mounting holes: {board_spec["hole_count"]} at {board_spec["hole_diameter_mm"]:.2f} mm
Trace width: {board_spec["trace_width_mm"]:.2f} mm
Components: {', '.join(component_details) or 'none'}
{no_change}

This is a physical KiCad PCB generated directly from the stated dimensions. PCIe slot geometry is provisional until an exact connector manufacturer and part number are selected; do not fabricate from a provisional footprint.'''
            requirements_path = folder / "requirements.txt"
            history = requirements_path.read_text(encoding="utf-8", errors="replace") + "\n\nFOLLOW-UP:\n" if requirements_path.exists() and current_spec else ""
            requirements_path.write_text(history + prompt, encoding="utf-8"); (folder / "AI-REVIEW.txt").write_text(review, encoding="utf-8")
            (folder / "README.txt").write_text("Physical PCB geometry draft. Run DRC and verify dimensions, clearances, hole sizes, nets, and fabrication rules before manufacturing.\n", encoding="utf-8")
            return self.send_json(200, {"project": folder.name, "output": review})
        with LOCK: result = ollama(prompt)
        code = extract_code(result)
        (folder / "requirements.txt").write_text(prompt, encoding="utf-8"); (folder / "AI-REVIEW.txt").write_text(result, encoding="utf-8"); (folder / "design.py").write_text(code, encoding="utf-8")
        (folder / "README.txt").write_text("AI-assisted draft. Review datasheets, component ratings, footprints, ERC, DRC, layout, and safety before fabrication.\n", encoding="utf-8")
        self.send_json(200, {"project": folder.name, "output": result})
    def project(self, value):
        candidate = (PROJECTS / safe_name(str(value))).resolve(); root = PROJECTS.resolve()
        if candidate.parent != root or not candidate.is_dir(): raise RuntimeError("Project folder was not found.")
        return candidate
    def build(self, body):
        folder = self.project(body.get("project")); script = folder / "design.py"; report = []
        board_spec_file = folder / "board-spec.json"
        if board_spec_file.exists():
            board = next(folder.glob("*.kicad_pcb"), None)
            if not board: raise RuntimeError("The physical PCB file is missing.")
            cli = KICAD.with_name("kicad-cli.exe")
            upgrade = hidden_run([str(cli), "pcb", "upgrade", "--force", str(board)], cwd=folder, capture_output=True, text=True, timeout=180)
            report += ["KICAD PCB FORMAT UPGRADE", upgrade.stdout, upgrade.stderr, f"Exit code: {upgrade.returncode}"]
            if upgrade.returncode != 0: raise RuntimeError((upgrade.stderr or upgrade.stdout or "KiCad could not upgrade the PCB file.").strip())
            project_file = board.with_suffix(".kicad_pro")
            if not project_file.exists(): project_file.write_text("{}\n", encoding="utf-8")
            drc = hidden_run([str(cli), "pcb", "drc", "--exit-code-violations", "--output", str(folder / "drc-report.txt"), str(board)], cwd=folder, capture_output=True, text=True, timeout=180)
            report += ["\nKICAD DRC", drc.stdout, drc.stderr, f"Exit code: {drc.returncode}"]
            preview_file = folder / "board-preview.png"
            render = hidden_run([str(cli), "pcb", "render", "--output", str(preview_file), "--width", "1400", "--height", "1000", "--side", "top", "--background", "opaque", str(board)], cwd=folder, capture_output=True, text=True, timeout=300)
            report += ["\nKICAD PCB RENDER", render.stdout, render.stderr, f"Exit code: {render.returncode}"]
            preview = "data:image/png;base64," + base64.b64encode(preview_file.read_bytes()).decode("ascii") if preview_file.exists() else ""
            output = "\n".join(x for x in report if x); (folder / "build-report.txt").write_text(output, encoding="utf-8")
            return self.send_json(200, {"ok": bool(preview), "output": output, "preview": preview})
        environment = os.environ.copy()
        symbols = str(CONFIG.get("symbols", ""))
        environment["KICAD_SYMBOL_DIR"] = symbols
        environment["KICAD10_SYMBOL_DIR"] = symbols
        run = None
        for attempt in range(3):
            run = hidden_run([str(ROOT / '.venv' / 'Scripts' / 'python.exe'), str(script)], cwd=folder, env=environment, capture_output=True, text=True, timeout=300)
            schematics = list(folder.glob("*.kicad_sch"))
            report += [f"SKiDL BUILD - ATTEMPT {attempt + 1}", run.stdout, run.stderr, f"Exit code: {run.returncode}"]
            if run.returncode == 0 and schematics:
                break
            if attempt == 2:
                break
            failure = (run.stderr or run.stdout or "No KiCad schematic was created.")[-6000:]
            original = script.read_text(encoding="utf-8", errors="replace")
            requirements_file = folder / "requirements.txt"
            requirements = requirements_file.read_text(encoding="utf-8", errors="replace") if requirements_file.exists() else ""
            repair_prompt = f'''Repair this failed SKiDL program. It must create a valid KiCad 10 schematic when executed. Import exactly: from skidl import Part, Net, ERC, generate_schematic, KICAD10, set_default_tool. Call set_default_tool(KICAD10). Components must use Part(library, symbol, value=...), nets must use Net('name'), and connections must use net += part[pin]. Finish with ERC() and generate_schematic(tool=KICAD10, file_='design', auto_stub=True). Never use or import Board, NetPoint, Resistor, Via, PCB, Pin, or any invented helper. Do not create PCB geometry: SKiDL produces the electrical schematic. Keep the requested circuit intent. Return the required REVIEW and SKIDL sections and no other prose.

ORIGINAL REQUIREMENTS:
{requirements}

FAILED PROGRAM:
{original}

BUILD FAILURE:
{failure}'''
            with LOCK:
                repaired = ollama(repair_prompt)
            (folder / f"AI-REPAIR-{attempt + 1}.txt").write_text(repaired, encoding="utf-8")
            try:
                repaired_code = extract_code(repaired)
            except Exception as repair_error:
                report += ["AUTOMATIC REPAIR", f"Repair response {attempt + 1} was unusable: {repair_error}"]
                continue
            (folder / f"design-failed-attempt-{attempt + 1}.py").write_text(original, encoding="utf-8")
            script.write_text(repaired_code, encoding="utf-8")
            for stale in folder.glob("*.kicad_sch"):
                stale.unlink(missing_ok=True)
            report += ["AUTOMATIC REPAIR", f"The local AI corrected the failed draft before attempt {attempt + 2}."]
        if run is None or run.returncode != 0 or not list(folder.glob("*.kicad_sch")):
            output = "\n".join(x for x in report if x)
            (folder / "build-report.txt").write_text(output, encoding="utf-8")
            raise RuntimeError("The requested schematic could not be generated correctly after automatic repair. No substitute drawing was created. Open the design report for the exact errors and revise the request.")
        cli = KICAD.with_name("kicad-cli.exe")
        preview = ""
        for schematic in folder.glob("*.kicad_sch"):
            upgrade = hidden_run([str(cli), "sch", "upgrade", "--force", str(schematic)], cwd=folder, capture_output=True, text=True, timeout=180)
            report += ["\nKICAD FORMAT UPGRADE", upgrade.stdout, upgrade.stderr, f"Exit code: {upgrade.returncode}"]
            if upgrade.returncode != 0:
                continue
            project_file = schematic.with_suffix(".kicad_pro")
            if not project_file.exists():
                project_file.write_text("{}\n", encoding="utf-8")
            erc = hidden_run([str(cli), "sch", "erc", "--exit-code-violations", "--output", str(folder / "erc-report.txt"), str(schematic)], cwd=folder, capture_output=True, text=True, timeout=180)
            report += ["\nKICAD ERC", erc.stdout, erc.stderr, f"Exit code: {erc.returncode}"]
            export_dir = folder / "preview"; export_dir.mkdir(exist_ok=True)
            drawing = hidden_run([str(cli), "sch", "export", "svg", "--output", str(export_dir), str(schematic)], cwd=folder, capture_output=True, text=True, timeout=180)
            report += ["\nKICAD DRAWING", drawing.stdout, drawing.stderr, f"Exit code: {drawing.returncode}"]
            svg_files = list(export_dir.glob("*.svg"))
            if svg_files:
                preview = "data:image/svg+xml;base64," + base64.b64encode(svg_files[0].read_bytes()).decode("ascii")
        for board in folder.glob("*.kicad_pcb"):
            drc = hidden_run([str(cli), "pcb", "drc", "--exit-code-violations", "--output", str(folder / "drc-report.txt"), str(board)], cwd=folder, capture_output=True, text=True, timeout=180)
            report += ["\nKICAD DRC", drc.stdout, drc.stderr, f"Exit code: {drc.returncode}"]
        output = "\n".join(x for x in report if x); (folder / "build-report.txt").write_text(output, encoding="utf-8")
        self.send_json(200, {"ok": run.returncode == 0 and bool(preview), "output": output or "Build finished without console output.", "preview": preview})
    def open_target(self, body):
        folder = self.project(body.get("project")); target = body.get("target")
        if target == "folder": subprocess.Popen(["explorer.exe", str(folder)])
        else:
            projects = list(folder.glob("*.kicad_pro"))
            schematics = list(folder.glob("*.kicad_sch"))
            boards = list(folder.glob("*.kicad_pcb"))
            if (folder / "board-spec.json").exists() and boards:
                subprocess.Popen([str(KICAD.with_name("pcbnew.exe")), str(boards[0])])
            elif schematics:
                subprocess.Popen([str(KICAD.with_name("eeschema.exe")), str(schematics[0])])
            elif boards:
                subprocess.Popen([str(KICAD.with_name("pcbnew.exe")), str(boards[0])])
            elif projects:
                subprocess.Popen([str(KICAD), str(projects[0])])
            else:
                subprocess.Popen([str(KICAD)])
        self.send_json(200, {"ok": True})

if __name__ == "__main__":
    parser = argparse.ArgumentParser(); parser.add_argument("--host", default="127.0.0.1"); parser.add_argument("--port", type=int, default=8095); args = parser.parse_args()
    PROJECTS.mkdir(parents=True, exist_ok=True); ThreadingHTTPServer((args.host, args.port), Handler).serve_forever()
