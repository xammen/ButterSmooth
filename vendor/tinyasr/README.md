# tinyasr, as we got it

the speech recognition behind dictation. `src` and `LICENSE` are those of https://github.com/dkaraush/tinyasr at
`c2e03f26442ab2e4b9e14c3919a85eede2f86d84` (29 december 2026, apache 2.0), not a letter changed. `Cargo.toml`, `rustfmt.toml` (so that
`cargo fmt` leaves their files alone) and this page are ours.

why it's in here and not a line in `Cargo.toml`: their repository carries the models of 75 languages, 1.3 GB, and cargo would fetch all
of it on every machine that builds us. the crate of that name on crates.io is older and has another licence.

to check that it is theirs, both say `f596a55ada330c910aa9c13bd56b6475279cfb08`:

```
git rev-parse HEAD:vendor/tinyasr/src
git rev-parse c2e03f26442ab2e4b9e14c3919a85eede2f86d84:src     # in their repository
```

to take a newer one, copy both again, change the numbers here and in `Cargo.toml`, and run `cargo test -p smooth-platform dictate`.
