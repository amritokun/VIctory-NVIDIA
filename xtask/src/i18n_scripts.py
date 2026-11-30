"""Check direct display literals without importing or executing repository scripts."""

import ast
import json
import re
from pathlib import Path


def has_text(text):
    return any(char.isalpha() for char in text)


def python_literals(expr):
    if isinstance(expr, ast.Constant) and isinstance(expr.value, str):
        yield expr.value
    elif isinstance(expr, ast.JoinedStr):
        for part in expr.values:
            yield from python_literals(part)
    elif isinstance(expr, ast.BinOp):
        if isinstance(expr.op, (ast.Add, ast.Mod)):
            yield from python_literals(expr.left)
        if isinstance(expr.op, ast.Add):
            yield from python_literals(expr.right)
    elif isinstance(expr, ast.Call) and isinstance(expr.func, ast.Attribute) and expr.func.attr == "format":
        yield from python_literals(expr.func.value)


def python_findings(path, source):
    display = {"print", "input", "exit", "SystemExit", "sys.exit", "sys.stdout.write", "sys.stderr.write", "parser.error"}
    help_entries = {"argparse.ArgumentParser", "ArgumentParser", "parser.add_argument", "parser.add_subparsers"}
    for node in ast.walk(ast.parse(source, filename=path)):
        if not isinstance(node, ast.Call):
            continue
        sink = ast.unparse(node.func)
        if sink in display:
            arguments = node.args
        elif sink in help_entries:
            arguments = [arg.value for arg in node.keywords if arg.arg in ("description", "help", "epilog")]
        else:
            continue
        for expr in arguments:
            if any(has_text(re.sub(r"\{[^{}]*\}|%(?:\([^)]+\))?[#0 +.\d-]*[a-zA-Z]", "", literal))
                   for literal in python_literals(expr)):
                yield path, expr.lineno, sink, ast.get_source_segment(source, expr)


def command_parts(line, pattern):
    start = 0
    for match in re.finditer(pattern, line):
        if match["split"] is not None:
            yield line[start:match.start()]
            start = match.end()
    yield line[start:]


def cmd_findings(path, source):
    for line_no, line in enumerate(source.splitlines(), 1):
        for part in command_parts(line, r'"[^"]*"|\^.|(?P<split>[&|]+)'):
            command = part.lstrip().removeprefix("@")
            echo = re.match(r"echo(?:\s+|[.(])(.*)", command, re.IGNORECASE)
            prompt = re.match(r"set\s+/p\s+[^=]+=(.*)", command, re.IGNORECASE)
            if echo and echo[1].strip().lower() not in ("on", "off"):
                sink, text = "echo", echo[1].strip()
            elif prompt:
                sink, text = "set /p", prompt[1].strip()
            else:
                continue
            printed = re.sub(r"%[^%]*%|![^!]*!|%~?\d|(?:\d?>+)\s*nul\b", "", text, flags=re.IGNORECASE)
            if has_text(printed):
                yield path, line_no, sink, text


def bash_findings(path, source):
    heredoc = None
    for line_no, line in enumerate(source.splitlines(), 1):
        command = line.strip()
        if heredoc is not None:
            if command == heredoc:
                heredoc = None
            continue
        if command.startswith("#"):
            continue
        match = re.search(r"(?<!<)<<-?\s*(['\"]?)([A-Za-z_]\w*)\1", command)
        if match:
            heredoc = match[2]
        separators = r'''"(?:\\.|[^"\\])*"|'[^']*'|\\.|(?P<split>;|&&|\|\||(?<!\S)[{}](?!\S)|(?<!\S)#.*$)'''
        for part in command_parts(command, separators):
            match = re.match(r"(?:(?:then|else|do)\s+)?(echo|printf)\s+(.+)", part.strip())
            if match:
                sink, text = match.groups()
                printed = re.sub(r"\$\([^)]*\)|\$\{[^}]*\}|\$\w+|%\d*[a-zA-Z]|\\[abefnrtv]"
                                 r"|^\s*-[enE]+\b|\d?>.*", "", text)
                if has_text(printed):
                    yield path, line_no, sink, text


def findings():
    scanners = {".py": python_findings, ".cmd": cmd_findings, ".bat": cmd_findings, ".sh": bash_findings}
    for file in sorted([*Path().iterdir(), *Path("scripts").rglob("*"), *Path("tools").rglob("*")]):
        scan = scanners.get(file.suffix.lower())
        if scan and file.is_file() and "tests" not in file.parts and not file.name.startswith("test_"):
            yield from scan(file.as_posix(), file.read_text(encoding="utf-8-sig"))


if __name__ == "__main__":
    print(json.dumps(list(findings())))
