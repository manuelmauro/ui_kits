# Writing this book

> **Planned.** This page isn't written yet.

How the book is built (`just book`, which needs mdBook) and how its code stays honest: every example lives in `crates/showcase/examples/book_*.rs` and is included into the pages with `\{{#include}}`, so `just ci` compiles it. It will also give the house style: the repository's terms (dp, skins, parts, phases, holders), second person, and present tense for what the code does today, with upcoming changes marked as such.
