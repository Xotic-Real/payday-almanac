# The Rattle standard library's licences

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
`3237c1496bb7566637d2bacf51c67d8c984d4e56`.

This site and its generator are not affiliated with or endorsed by Anthropic.
