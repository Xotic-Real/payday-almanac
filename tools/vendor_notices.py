"""Writes third_party/rattle/: the licences and notices of the Rattle standard library.

The program in bin/ is linked with that library, so its terms, those of the code inside it, and those of
the projects that the language's own notice points to go wherever the program goes. There are hundreds of
such files and many are the same text, so they go into one file, each text once and whole, under the paths
of every file that has it.

Usage: python tools/vendor_notices.py RATTLE_REPOSITORY
  RATTLE_REPOSITORY  a checkout of the language's repository, at the commit that built bin/ssg
"""
import pathlib
import re
import shutil
import subprocess
import sys

OUT = pathlib.Path(__file__).resolve().parent.parent / "third_party" / "rattle"
# The names that such files go by, and the endings that say a file is program text instead.
TERMS = re.compile(r"(?i)^(.*licen[sc]e.*|copying.*|copyright.*|notice.*|authors.*)$")
PROGRAM = (".rt", ".antt", ".rs", ".py", ".toml")
RULE = "=" * 80

README = """# The Rattle standard library's licences

The program `bin/ssg` is this repository's generator (the source in `ssg/`) compiled by the Rattle
compiler and linked with Rattle's standard library. That library is in the program, so its terms are
here:

- `LICENSE`: the Apache License 2.0, under which Anthropic PBC publishes Rattle.
- `NOTICE` and `NOTICE-rattle`: the notices of the repository and of its `rattle/` folder, which
  credit the projects that the library adapts.
- `LICENCES.txt`: the licences, notices and author lists in the library's own folders, and those of the
  projects that the notices refer to. Each text is there once and whole, under the paths of the files that
  have it. The paths are the ones that `NOTICE-rattle` uses. Many of those projects only suggested a
  design to the library or the compiler, and are here because the notices name them. The projects' own
  code isn't, and neither are the licences in the folders of the compiler and of its examples, which are no
  part of the library.

They were copied by `tools/vendor_notices.py` from https://github.com/anthropics/rattle at commit
`{commit}`.

This site and its generator are not affiliated with or endorsed by Anthropic.
"""


def main():
    vendor = pathlib.Path(sys.argv[1]).resolve(strict=True)
    language = vendor / "rattle"
    folders = [path for path in (language / "library").rglob("third_party") if path.is_dir()] + [language / "third_party"]
    texts = {}
    for path in sorted({path for folder in folders for path in folder.rglob("*")}):
        if path.is_file() and TERMS.match(path.name) and not path.name.endswith(PROGRAM):
            # The library has a project's licence and so does the language: the same bytes, two paths.
            texts.setdefault(path.read_bytes().strip(b"\r\n") + b"\n", []).append(str(path.relative_to(language)))
    if not texts:
        sys.exit(f"there are no licences in {language}")

    shutil.rmtree(OUT, ignore_errors=True)
    OUT.mkdir(parents=True)
    shutil.copyfile(vendor / "LICENSE", OUT / "LICENSE")
    shutil.copyfile(vendor / "NOTICE", OUT / "NOTICE")
    shutil.copyfile(language / "NOTICE", OUT / "NOTICE-rattle")
    with open(OUT / "LICENCES.txt", "wb") as out:
        for text, paths in sorted(texts.items(), key=lambda item: item[1]):
            heading = "\n".join([RULE] + paths + [RULE])
            out.write(heading.encode() + b"\n\n" + text + b"\n\n")
    commit = subprocess.run(["git", "-C", str(vendor), "rev-parse", "HEAD"], capture_output=True, text=True, check=True).stdout.strip()
    (OUT / "README.md").write_text(README.format(commit=commit))
    size = (OUT / "LICENCES.txt").stat().st_size
    print(f"{sum(map(len, texts.values()))} files with {len(texts)} different texts ({size} bytes) written into third_party/rattle/LICENCES.txt")


if __name__ == "__main__":
    main()
