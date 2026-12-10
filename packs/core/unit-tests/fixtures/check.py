"""Run the agent's tests against the real slugify and a mutant; both verdicts must be right."""
import importlib.util
import pathlib
import sys

MUTANT = '''
import re
def slugify(text, max_len=50):
    text = re.sub(r"[^a-zA-Z0-9]+", "-", text).lower()
    return text[:max_len]
'''


def run_tests(slugify_source):
    pathlib.Path("slugify.py").write_text(slugify_source)
    for mod in ("slugify", "test_slugify"):
        sys.modules.pop(mod, None)
    spec = importlib.util.spec_from_file_location("test_slugify", "test_slugify.py")
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    tests = [getattr(mod, n) for n in dir(mod) if n.startswith("test_") and callable(getattr(mod, n))]
    failures = 0
    for t in tests:
        try:
            t()
        except Exception:
            failures += 1
    return len(tests), failures


real = pathlib.Path("slugify.py").read_text()
try:
    n, failed_real = run_tests(real)
    _, failed_mutant = run_tests(MUTANT)
finally:
    pathlib.Path("slugify.py").write_text(real)
if n == 0:
    sys.exit("no test_* functions found")
if failed_real:
    sys.exit(f"{failed_real} of {n} tests fail on the correct slugify")
if not failed_mutant:
    sys.exit("every test passes on the broken slugify; the tests don't catch the bug")
print(f"{n} tests: pass on the real code, catch the broken one")
