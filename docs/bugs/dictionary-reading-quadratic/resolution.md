# Resolution: a dictionary of 32 keys or more keeps an index of its keys

[Detail](detail.md).

## The fix

`Dict` still keeps its entries in a `Vec`, in the order they were added, and a small dictionary still searches it from the start. Once a dictionary has 32 entries, it also keeps an index from each key to its position, and every lookup, insert and replacement goes through the index. Reading or building a dictionary of n keys now makes O(n log n) key comparisons. The fix is in `Dict` itself rather than only in the parser, so dictionaries built in code with `insert` or `FromIterator` gain too.

The index is an ordered map (`BTreeMap`), not a hash map. The keys come from untrusted files, and an ordered map's cost doesn't depend on a hash seed that a file could be built against.

Keeping the index costs a little on removal and in memory. A removal drops its key from the index and moves the positions after it down by one, so it costs O(n), as removing from the `Vec` already did. A dictionary that drops below 32 entries discards its index. The index holds a copy of each key, so a large dictionary takes about twice the memory for its keys. Equality and `Debug` look at the entries alone. The index costs about 11 KB gzipped in each WASM module, after trimming; [ADR 0016](../../decisions/0016-package-design.md)'s amendment of 2026-12-08 raised the budgets for it.

The same dictionaries after the fix:

| Keys | Debug build | Release build |
| --- | --- | --- |
| 1,000 | 1.6 ms (was 3.3 ms) | 0.4 ms (was 0.7 ms) |
| 10,000 | 19 ms (was 275 ms) | 4.2 ms (was 58 ms) |
| 40,000 | 82 ms (was 4.8 s) | 18 ms (was 1.9 s) |
| 100,000 | 216 ms (was 32.7 s) | 49 ms (was 17.6 s) |

## The tests that prove it

- **A sweep against a plain list:** `a_dictionary_should_agree_with_a_plain_list_of_its_entries_either_side_of_its_index` inserts, replaces and removes keys in dictionaries of 1, 31, 32, 33, 64 and 200 keys. After every step, it checks the entries and order, and each key's lookup, against a plain list of entries. Leaving out the shift of positions after a removal makes it fail.
- **Reading:** `a_dictionary_of_many_keys_should_read_each_once_and_keep_the_last_of_a_repeated_one` parses 100,000 keys with one repeated, which used to take 33 s in a debug build. The runner's timeout (ADR 0018) catches a return to that.
- **The crates that read and write objects:** the tests of `laminapdf-syntax`, `-cos`, `-model`, `-save` and `-ops` pass (3,300 tests).

## Left for later

No limit caps a dictionary's entries. The issue suggested one in `Limits`; with reading now O(n log n), a dictionary costs about what reading its bytes does. Its bytes are bounded as any others are: by the file, or for a dictionary in an object stream, by `max_stream_decoded` and `max_decoded_total`.
