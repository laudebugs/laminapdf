# The 400,000-element sanitise test ran past its time limit on the Intel Mac

[Resolution](resolution.md).

## What we saw

The nightly's macOS x64 Rust leg (run 48613312685, 2026-12-10) killed `laminapdf-ops`' `a_structure_tree_of_four_hundred_thousand_elements_sanitises` at nextest's 120 s limit, after 129.3 s.

## How to reproduce

`cargo nextest run -p laminapdf-ops --test sanitise_review a_structure_tree_of_four_hundred_thousand_elements_sanitises` takes 116 s on an Apple silicon laptop.

## Cause

The test is slow, not stuck. A sample of the running test shows its time spent parsing each of the tree's objects through the unoptimised (debug) build, growing in step with the tree. Over the ten nightlies from 3 to 10 December it took 54 to 129 s on the Intel Mac, with no trend (108 s on 4 December, 58 s on 8 December): the runner's speed varies, and the slowest runs cross 120 s. The test proves that a long tagged document fits the sanitiser's work budget, so shrinking the tree would stop it proving that.
