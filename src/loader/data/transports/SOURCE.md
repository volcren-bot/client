These TSV files are copied from https://github.com/Skretzo/shortest-path
(`src/main/resources/transports/`) at commit 4fd7d4a220c06781145dd7ba21e9a1e46ed0fc27,
under the BSD-2-Clause license in `LICENSE`. They are the last-resort copy the loader uses when
it is offline and has no cache. Bump them together with `COMMIT` in `src/transports.rs`.

`teleportation_levers.tsv` follows that copy except for the wilderness lever, which the game
now offers with a destination option instead of `Pull`: its single row is split into the two
options, each pulled in game to confirm where it lands.

`additions.tsv` is ours, not upstream's: rows upstream doesn't have, in its format, added to every
copy of `transports.tsv` (bundled or downloaded).
