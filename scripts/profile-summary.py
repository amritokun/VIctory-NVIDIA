"""Lit un profil écrit par VICTORY_PROFILE=<de>,<à>,<ms>,<fichier> (version de diagnostic) et dit où va le temps de
chaque fil : les fonctions de la couche les plus présentes dans ses piles (temps inclus), et ses feuilles (temps
propre). Les adresses `module+rva` de victory.exe sont traduites en noms avec le fichier de symboles voisin
(victory.pdb), par dbghelp.dll de Windows. Seule la bibliothèque standard est utilisée.

    python -I scripts/profile-summary.py profil.txt --exe target\\diag\\victory.exe [--threads 6] [--top 25]

Le fichier : `thread <id> <start> <cpu ms> <samples> <name>`, puis
`stack <thread> <phase> <count> <frame>;<frame>;...` (la plus interne d'abord).
"""
import argparse
import collections
import ctypes
import os
import re
import sys
from ctypes import wintypes

BASE = 0x1_4000_0000


class SymbolInfo(ctypes.Structure):
    _fields_ = [('SizeOfStruct', wintypes.ULONG), ('TypeIndex', wintypes.ULONG), ('Reserved', ctypes.c_uint64 * 2),
                ('Index', wintypes.ULONG), ('Size', wintypes.ULONG), ('ModBase', ctypes.c_uint64), ('Flags', wintypes.ULONG),
                ('Value', ctypes.c_uint64), ('Address', ctypes.c_uint64), ('Register', wintypes.ULONG), ('Scope', wintypes.ULONG),
                ('Tag', wintypes.ULONG), ('NameLen', wintypes.ULONG), ('MaxNameLen', wintypes.ULONG), ('Name', ctypes.c_wchar * 1024)]


class Symbols:
    """Les noms des fonctions d'une image, par dbghelp."""

    def __init__(self, exe):
        self.ok = False
        self.cache = {}
        if not exe or not os.path.exists(exe):
            return
        self.dbghelp = ctypes.WinDLL('dbghelp.dll')
        self.process = wintypes.HANDLE(0x5EED)
        self.dbghelp.SymSetOptions.argtypes = [wintypes.DWORD]
        self.dbghelp.SymSetOptions(0x2 | 0x4)  # noms démêlés, chargement à la demande
        self.dbghelp.SymInitializeW.argtypes = [wintypes.HANDLE, wintypes.LPCWSTR, wintypes.BOOL]
        if not self.dbghelp.SymInitializeW(self.process, os.path.dirname(os.path.abspath(exe)), False):
            return
        self.dbghelp.SymLoadModuleExW.argtypes = [wintypes.HANDLE, wintypes.HANDLE, wintypes.LPCWSTR, wintypes.LPCWSTR,
                                                 ctypes.c_uint64, wintypes.DWORD, ctypes.c_void_p, wintypes.DWORD]
        self.dbghelp.SymLoadModuleExW.restype = ctypes.c_uint64
        self.ok = bool(self.dbghelp.SymLoadModuleExW(self.process, None, os.path.abspath(exe), None, BASE, 0, None, 0))
        self.dbghelp.SymFromAddrW.argtypes = [wintypes.HANDLE, ctypes.c_uint64, ctypes.POINTER(ctypes.c_uint64), ctypes.POINTER(SymbolInfo)]

    def name(self, rva):
        if not self.ok:
            return None
        if rva not in self.cache:
            info = SymbolInfo()
            info.SizeOfStruct = 88   # sizeof(SYMBOL_INFOW) avec un seul caractère de nom : ce que dbghelp attend
            info.MaxNameLen = 1023
            moved = ctypes.c_uint64(0)
            found = self.dbghelp.SymFromAddrW(self.process, BASE + rva, ctypes.byref(moved), ctypes.byref(info))
            self.cache[rva] = short(info.Name) if found else None
        return self.cache[rva]


def short(name):
    """Sans les paramètres de types ni le suffixe de hachage : ce qui se lit."""
    name = re.sub(r'::h[0-9a-f]{16}$', '', name)
    depth, out = 0, []
    for ch in name:
        if ch == '<':
            depth += 1
        elif ch == '>':
            depth -= 1
        elif depth == 0:
            out.append(ch)
    name = ''.join(out).replace('impl$', 'impl').replace('::{{closure}}', '{}').replace('closure$', '{}')
    return name[-110:]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('profile')
    ap.add_argument('--exe', default='', help="l'image dont les piles donnent les adresses (son .pdb à côté)")
    ap.add_argument('--threads', type=int, default=6)
    ap.add_argument('--top', type=int, default=22)
    ap.add_argument('--only', default='', help='ne montrer que les fils dont le nom contient ce texte')
    a = ap.parse_args()
    symbols = Symbols(a.exe)
    module = os.path.basename(a.exe).lower() if a.exe else ''
    threads, stacks = {}, collections.defaultdict(list)
    for line in open(a.profile, encoding='utf-8', errors='replace'):
        parts = line.rstrip('\n').split(' ', 5)
        if parts[0] == 'thread' and len(parts) >= 5:
            threads[parts[1]] = dict(start=parts[2], cpu=float(parts[3]), samples=int(parts[4]), name=parts[5] if len(parts) > 5 else '')
        elif parts[0] == 'stack':
            p = line.rstrip('\n').split(' ', 4)
            if len(p) == 5:
                stacks[p[1]].append((int(p[3]), p[4].split(';')))
    if not threads:
        sys.exit('aucun fil dans ce fichier')

    def label(frame):
        m = re.match(r'^(.*)\+(0x[0-9a-fA-F]+)$', frame)
        if m and module and m.group(1).lower() == module:
            return symbols.name(int(m.group(2), 16)) or frame
        return m.group(1) if m else frame   # les autres modules : leur nom suffit

    print(f"symboles : {'oui' if symbols.ok else 'non (adresses brutes)'} ; {len(threads)} fils, {sum(len(v) for v in stacks.values())} piles distinctes")
    order = sorted(threads, key=lambda t: -threads[t]['cpu'])
    groups = collections.Counter()
    for tid in order:
        name = re.sub(r'[-_ ]?\d+$', '', threads[tid]['name'] or threads[tid]['start'].split('+')[0])
        groups[name] += threads[tid]['cpu']
    print('processeur par famille de fils (ms) : ' + ', '.join(f'{n or "?"} {c:.0f}' for n, c in groups.most_common(14)))
    shown = 0
    for tid in order:
        t = threads[tid]
        if a.only and a.only.lower() not in (t['name'] + ' ' + t['start']).lower():
            continue
        total = sum(c for c, _ in stacks[tid])
        if not total:
            continue
        shown += 1
        if shown > a.threads:
            break
        print(f"\n=== fil {tid}  « {t['name'] or t['start']} »  {t['cpu']:.0f} ms de processeur, {t['samples']} échantillons")
        inclusive, leaf = collections.Counter(), collections.Counter()
        for count, frames in stacks[tid]:
            names = [label(f) for f in frames]
            leaf[names[0]] += count
            for n in set(names):
                inclusive[n] += count
        print('  -- feuilles (où le fil se trouve)')
        for n, c in leaf.most_common(a.top // 2):
            print(f'  {100 * c / total:5.1f} %  {n}')
        print('  -- fonctions présentes dans la pile (temps inclus)')
        for n, c in inclusive.most_common(a.top):
            print(f'  {100 * c / total:5.1f} %  {n}')


if __name__ == '__main__':
    main()
