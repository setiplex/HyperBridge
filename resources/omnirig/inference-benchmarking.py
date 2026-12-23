#!/usr/bin/env python3
import json
import statistics
import sys
import time
import urllib.error
import urllib.request

API = "http://127.0.0.1:11434/api/generate"
MODEL = "gpt-oss:20b"
PROMPT = (
    "Explain in practical terms how virtualization isolates CPU, memory, storage, "
    "and devices. Give exactly five concise bullet points."
)


def generate(prompt):
    payload = json.dumps({"model": MODEL, "prompt": prompt, "stream": False, "options": {"num_predict": 220}}).encode()
    request = urllib.request.Request(API, data=payload, headers={"Content-Type": "application/json"})
    with urllib.request.urlopen(request, timeout=900) as response:
        return json.load(response)


def seconds(nanoseconds):
    return float(nanoseconds or 0) / 1_000_000_000


def rate(count, duration):
    duration = seconds(duration)
    return float(count or 0) / duration if duration else 0.0


print("=" * 66)
print(" INFERENCE BENCHMARKING · Ollama")
print("=" * 66)
print(f"Model: {MODEL}")
print("Warm-up: loading model and preparing GPU…")
try:
    generate("Reply with only the word ready.")
except (urllib.error.URLError, TimeoutError) as error:
    print(f"\nOllama benchmark could not start: {error}")
    input("\nPress Enter to close.")
    sys.exit(1)

runs = []
for index in range(1, 4):
    print(f"\nRunning measured test {index} of 3…", flush=True)
    started = time.perf_counter()
    result = generate(PROMPT)
    wall = time.perf_counter() - started
    row = {
        "prompt_tokens": result.get("prompt_eval_count", 0),
        "prompt_rate": rate(result.get("prompt_eval_count"), result.get("prompt_eval_duration")),
        "output_tokens": result.get("eval_count", 0),
        "output_rate": rate(result.get("eval_count"), result.get("eval_duration")),
        "load": seconds(result.get("load_duration")),
        "total": seconds(result.get("total_duration")) or wall,
    }
    runs.append(row)
    print(f"  Prompt processing : {row['prompt_rate']:.2f} tokens/sec ({row['prompt_tokens']} tokens)")
    print(f"  Token generation  : {row['output_rate']:.2f} tokens/sec ({row['output_tokens']} tokens)")
    print(f"  Model load time   : {row['load']:.3f} sec")
    print(f"  Total response    : {row['total']:.3f} sec")

print("\n" + "-" * 66)
print(" THREE-RUN AVERAGE")
print("-" * 66)
print(f"Prompt processing : {statistics.mean(r['prompt_rate'] for r in runs):.2f} tokens/sec")
print(f"Token generation  : {statistics.mean(r['output_rate'] for r in runs):.2f} tokens/sec")
print(f"Model load time   : {statistics.mean(r['load'] for r in runs):.3f} sec")
print(f"Total response    : {statistics.mean(r['total'] for r in runs):.3f} sec")
print("=" * 66)
input("\nPress Enter to close.")
