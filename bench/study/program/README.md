# The program as the study used it

`study.rs` indexed, searched, packed and measured. `sealed.rs` measured the encrypted size. `threads.rs` compared vectors made with one
thread and with four. They are kept as they ran and are not built with the program, because its records and its search have changed since.

They belong to an older state of the program, which this repository keeps as the tag `study`, with these files in `examples/`:
`git checkout study && cargo run --release --example study -- FOLDER QUESTIONS PROJECT…`. The first 19 projects were indexed
a little earlier, with one copy of the model on four threads instead of four copies on one. Everything else was the same.
