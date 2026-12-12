# VODKA RaceFirst patch

A small offline single-player patch for the Xbox Series GTA VI 1.0.2.1 build tested under VODKA 0.6.3. The tool builds a separate `story000_script.rpf` from a local game installation. This repository contains source code only.

## What v0.1 does

The shared race script sends the first-place outcome to its prize calculation when it would normally send second, third, or an unplaced finish. Failure and DNF follow their original branches. Coverage is limited to races that use this shared handler.

The standings and finish display still use the actual finishing position. The test game loaded the modified script and the player reported a payout while the result screen showed their actual place. The amount was not compared against an unmodified run. A recorded win and unlocks have not been verified.

## Build and apply to a test copy

Install Rust and use a terminal with the C++ build tools available on Windows. Run this from the repository directory, replacing the example paths with your game directory and a new output file.

```powershell
cargo run --locked --release -- "D:\Example\Game" "D:\Example\RaceFirst-Test\story000_script.rpf"
```

The game directory must contain `game_scarlett_master.exe` and `pack/story000/story000_script.rpf`. The tool accepts only the build hashes it was tested against. It validates the modified script and both signed tables of contents before creating the output, and refuses to overwrite a file.

Place the output at `pack/story000/story000_script.rpf` in a separate test installation. Run VODKA against that directory with a copy of your save. To revert, use your original game directory.

## References

- [vicerpf](https://github.com/0x000NULL/vicerpf) reads and verifies the local archives.
- [GTA VI script VM documentation](https://www.leonidapedia.wiki/code/vm) describes the instruction format.
