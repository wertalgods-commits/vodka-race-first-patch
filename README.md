# VODKA Race First

An offline story-mode patch for GTA VI Xbox Series build 1.0.2.1, tested under VODKA 0.6.3. The tool builds a separate `story000_script.rpf` from your local game files. This repository distributes the generator source.

## Race payouts and challenge records

- **Race payouts.** The shared race handler sends the first-place outcome to the prize calculation for completed second, third, and unplaced finishes. The standings still display the actual finishing position.
- **Timed challenges.** An eligible finish through the shared challenge handler records a time 1,000 ms below the previous record for that course, with a floor of 1 ms. The course's gold threshold supplies the starting time when there is no prior record.
- **Scored challenges.** An eligible finish through the same handler records one point above the previous best score or, for a first record, one point above the gold threshold. Scores cap at the signed 32-bit maximum.
- **Medals.** The challenge handler records gold alongside the new result. Eligibility checks still gate the update. A missing or nonpositive result is skipped.

The generator reproduces the local gameplay-test archive byte for byte. The shared handler was also checked for consecutive records, the first-record thresholds, and ineligible results in a VM instruction simulation. Individual events, unlocks, and payout amounts have not been exhaustively verified in game.

## Build and apply to a test copy

Install Rust and use a terminal with the C++ build tools available on Windows. Run from this repository, replacing the example paths with your clean game directory and a new output file.

```powershell
cargo run --locked --release -- "D:\Example\Game" "D:\Example\RaceFirst-Test\story000_script.rpf"
```

Add `--payout-only` before the two paths to generate the original v0.1.0 payout patch.

The clean game directory must contain `game_scarlett_master.exe` and `pack/story000/story000_script.rpf`. The generator checks the input build hashes, verifies both archive tables of contents, and reads back the patched script before creating the output. It requires a new output filename.

Place the result at `pack/story000/story000_script.rpf` in a separate test installation. Run VODKA against that directory with a copy of your save. To revert, use your original game directory and save profile.

## References

- [vicerpf](https://github.com/0x000NULL/vicerpf) reads and verifies the local archives.
- [GTA VI script VM documentation](https://www.leonidapedia.wiki/code/vm) describes the instruction format.
