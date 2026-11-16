# gauntlets-hook-v2

Seven transparent 320×240 poses; contact at 90 ms, total 400 ms. Each PNG has its prompt or exact derivation beside it. The final pose is an unchanged RGBA copy of the game rest reference. The penultimate pose uses that same art translated slightly down, preserving its hand and weapon proportions. Generated action poses are uniformly scaled, never stretched.

One hand per image. `right/` contains the hook; `left/` holds a constant guard. `manifest.json` uses the standard frame shape for the right and adds `left_source` for pairing; `manifest-left.json` is an independent standard-shape left timeline. Gauntlet rest cells are 576×240; both are centre-cropped at x=128 to the requested 320×240 viewport, with no glow sheets composited. Engine rest offsets remain an integration concern.

Source art for Claude to integrate. Existing game files are unchanged. Final-rest pixels were checked against the reference; generated intermediate anatomy/proportions are art-directed approximations and still require playback review in the game. No in-game test or perfect temporal interpolation is claimed.
