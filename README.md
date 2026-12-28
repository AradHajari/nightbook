# The program as the study ran it

This tag of [Nightbook](https://github.com/AradHajari/nightbook) holds the state of the program with which the 59 projects of the study in
`docs/PAPER.md` were indexed and searched, so that the study can be run again. It is older than the first release, and nothing else is meant
to be done with it: to use Nightbook, take the latest release.

`bench/study/parts.py` makes the input, and `cargo run --release --example study -- FOLDER QUESTIONS PROJECT…` indexes, searches and measures.
The plan, the questions, the answers and the grades are in `bench/study/` of the main branch.
