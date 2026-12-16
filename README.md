# PHASER

SpaceKidLabs' own phaser. It's a clean chain of allpass stages (4, 8 or 12, or two chains with Dual), and each stage drifts a little on its own. The sweep can move freely, follow the host's bars or follow the drums, and the two sides can sweep opposite ways. "PHASER" is a working name.

![PHASER](docs/phaser-editor.png)

- **Motion**:
  - **Free**: the sweep follows an LFO at **Rate**.
  - **Sync**: one sweep up and back per 2 bars, or per the length you pick. Lengths run from 1/4 to 4 bars, with triplet (T) and dotted (.) values on the Rate slider and quick buttons for 1/4, 1/2, 1 bar, 2 and 4 bars. While the host plays, the sweep is locked to its bars; while it's stopped, the sweep runs at the host tempo.
  - **Hits**: loud hits push the notches up, then they glide back down. **Sens** is the level that pushes the sweep all the way. **Glide** sets how slowly the notches come back down.
- **Stages**: **4** gives two notches, **8** gives four (the ear test's setting) and **12** gives six. **Dual** adds a second chain of the same size, 2.3 times higher, and mixes the two.
- **Depth** sets how far the sweep goes, up to six octaves. At the default 76 % around 725 Hz, it runs from 150 Hz to 3.5 kHz, as in the ear test.
- **Centre** is the middle of the sweep.
- **Feedback** sharpens the peaks between the notches.
- **Drift**: each stage wanders a little on its own, so the notches never move quite in step. At 50 % each stage moves up to ±12 %, the setting starred in the ear test; at 100 % it's ±24 %.
- **Cross**: at 0 % both sides sweep together; at 100 % the right side sweeps the opposite way. In Free and Sync it shifts the right side's phase by up to half a cycle. In Hits it mirrors the right side's sweep.
- **Mix**: at 50 % you hear the dry sound and the phased sound equally, the classic phaser. At 100 % you hear only the phased sound. **Out** sets the output level.

The output is trimmed by the mix's power, so it stays about as loud as the dry sound at any Feedback, Stages or Dual setting. On the ear-test clip, every preset is within 2 dB of dry.

**The notch map** shows the last 4.5 seconds of the phaser's response across time, with frequency up the side on a log scale. The left side is on top and the right side below. It's worked out from each moment's own stage frequencies, drift included. Ink marks where the response cuts. The host's beats and bars are drawn over it, and in Hits mode the input's envelope runs along the bottom.

Each stage is a first-order allpass in trapezoidal form. Feedback comes from the last stage and is solved within the same sample (zero-delay), so the peaks stay in tune all the way up. There's no filter and no saturation in the loop: everything is linear, so silence in, silence out. Each stage sits at its own fixed ratio of the sweep (0.62 to 1.55, like real parts), times a slow, smooth random wander. There is no latency.

The sound was picked by ear in three rounds (NAPKIN "PHASER · signature"):
- Round 1 stars: SYNCED, ENVELOPE, CROSS.
- Round 2 stars: SYNC 2 BARS, ENV SMOOTH.
- Round 3, on the phaser's sound itself: DRIFT, DUAL, CLEAN.

The first six factory presets are those stars. "Two Bar Drift" matches the CLEAN render to within 0.4 dB of the 1/3-octave spectrogram; two neighbouring ear-test takes differ by 1.7 dB.

The window was picked in NAPKIN "PHASER · mockups": layout 1, Notch map, in Lime. It uses the ODD DIODE family look.

## Build

```
cargo xtask bundle phaser --release && /usr/bin/python3 scripts/bundle-au.py
```

Tests: `cargo test --release`. To listen to every factory preset on a 24-bit WAV (mono or stereo), with the host "playing" at a given bpm:
`cargo run --release --example render -- in.wav out_dir [bpm]`.

Standalone window for screenshots: `cargo run --release --features demo --bin phaser-demo -- --backend dummy`.
