# Windows hardware diagnostics (experimental)

A standalone, standard-library Python collector proposed for issue #1129. It complements rather than replaces the frame-log summary in PR #426.

Run on Windows with Python 3.12 and NVIDIA drivers:

    python hardware_diagnostics.py > hardware-report.json

PowerShell and nvidia-smi are invoked using absolute paths derived from Windows environment variables, not a PATH search. Missing tools or failed commands produce unavailable or null fields. Review the report before sharing. No intentional network access, game file access, or automatic upload. No administrator privileges are intended.

Tests:

    python -m unittest test_hardware_diagnostics -v

An earlier version of the collector and four mocked tests were included in the successful 43-test Windows CI run on the development branch:
https://github.com/Eduralonso/VIctory-NVIDIA/actions/runs/46169853801

The initial standalone Windows CI run also passed:
https://github.com/Eduralonso/VIctory-NVIDIA/actions/runs/46170766657

Additional field validation and regression tests were added during draft preparation; rerun CI before marking ready. Real NVIDIA hardware validation is pending. This is not a compatibility certification, benchmark, or security guarantee. The collector assumes a trusted local Windows environment; environment-derived executable paths are not signature-verified.
