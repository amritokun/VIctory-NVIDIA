"""Local-only Windows hardware report; no game files or network access."""
import csv
import json
import platform
import re
import os
from pathlib import Path
import subprocess


def run(args):
    if not Path(args[0]).is_absolute():
        return None
    try:
        return subprocess.run([str(a) for a in args], capture_output=True, text=True, timeout=15, check=True).stdout
    except (OSError, subprocess.SubprocessError, UnicodeError):
        return None


def parse_gpu(raw):
    result = []
    for row in csv.reader((raw or '').splitlines()):
        if len(row) != 3:
            continue
        name, memory, driver = (v.strip() for v in row)
        if (name and len(name) <= 256 and name.isprintable()
                and re.fullmatch(r'[0-9]{1,9}', memory)
                and re.fullmatch(r'[0-9]{1,8}(?:\.[0-9]{1,8}){1,3}', driver)):
            result.append({'name': name, 'vram_mib': int(memory), 'driver': driver})
    return result


def collect():
    if platform.system() != 'Windows':
        raise SystemExit('Windows is required.')
    root = Path(os.environ.get('SystemRoot', r'C:\Windows'))
    ps = root / 'System32/WindowsPowerShell/v1.0/powershell.exe'
    raw = run([ps, '-NoProfile', '-NonInteractive', '-Command', "[pscustomobject]@{cpu=(Get-CimInstance Win32_Processor | Select-Object -ExpandProperty Name);ram_bytes=(Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory;windows_build=(Get-CimInstance Win32_OperatingSystem).BuildNumber} | ConvertTo-Json -Compress"]) if ps.is_file() else None
    try:
        data = json.loads(raw or '{}')
    except ValueError:
        data = {}
    if not isinstance(data, dict):
        data = {}
    cpu = data.get('cpu')
    if isinstance(cpu, list):
        cpu = [v for v in cpu if isinstance(v, str) and len(v) <= 256 and v.isprintable()][:64]
    elif not isinstance(cpu, str) or len(cpu) > 256 or not cpu.isprintable():
        cpu = None
    ram = data.get('ram_bytes')
    if type(ram) is not int or not 0 < ram <= 2**60:
        ram = None
    build = data.get('windows_build')
    if not isinstance(build, str) or not re.fullmatch(r'[0-9]{1,10}', build):
        build = None
    smi = root / 'System32/nvidia-smi.exe'
    if not smi.is_file():
        smi = Path(os.environ.get('ProgramFiles', r'C:\Program Files')) / 'NVIDIA Corporation/NVSMI/nvidia-smi.exe'
    gpu = parse_gpu(run([smi, '--query-gpu=name,memory.total,driver_version', '--format=csv,noheader,nounits'])) if smi.is_file() else []
    return {'schema_version': 1, 'cpu': cpu, 'ram_bytes': ram, 'windows_build': build, 'nvidia_gpus': gpu, 'gpu_status': 'ok' if gpu else 'unavailable'}


if __name__ == '__main__':
    print(json.dumps(collect(), indent=2, ensure_ascii=True))
