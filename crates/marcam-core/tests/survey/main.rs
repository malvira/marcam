//! The survey items' regression tests on the op test parts (`tests/fixtures/op_tests`), through
//! the shared helper `tests/op_parts/mod.rs`. One test binary: each file beside this one is a
//! module of it, and a test is `<file>::<test>`
//! (`cargo test -p marcam-core --test survey op_parts_survey13::`). A new file here needs its
//! `mod` line below (`scripts/check-test-mods.mjs` says when one is missing).

#[path = "../common/mod.rs"]
mod common;
#[path = "../op_parts/mod.rs"]
mod op_parts;

mod op_parts_survey11;
mod op_parts_survey13;
mod op_parts_survey15;
mod op_parts_survey16;
mod op_parts_survey17;
mod op_parts_survey18;
mod op_parts_survey2;
mod op_parts_survey22;
mod op_parts_survey26;
mod op_parts_survey26c;
mod op_parts_survey26f;
mod op_parts_survey26s;
mod op_parts_survey26t;
mod op_parts_survey27;
mod op_parts_survey28;
mod op_parts_survey29;
mod op_parts_survey3;
mod op_parts_survey30;
mod op_parts_survey31;
mod op_parts_survey32;
mod op_parts_survey33;
mod op_parts_survey34;
mod op_parts_survey35;
mod op_parts_survey36;
mod op_parts_survey37;
mod op_parts_survey39;
mod op_parts_survey40;
mod op_parts_survey41;
mod op_parts_survey42;
mod op_parts_survey43;
mod op_parts_survey44c;
mod op_parts_survey44e;
mod op_parts_survey44f;
mod op_parts_survey44m;
mod op_parts_survey44s;
mod op_parts_survey44t;
mod op_parts_survey45;
mod op_parts_survey47;
mod op_parts_survey48;
mod op_parts_survey49;
mod op_parts_survey5;
mod op_parts_survey50;
mod op_parts_survey7;
mod op_parts_survey8;
