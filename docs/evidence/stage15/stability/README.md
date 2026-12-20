# Stability (Stage 15)

At the user's request to shorten testing (m73376, 2026-12-20), Stage 15 did **not** repeat the 40-minute GUI stability run and did not run a separate short stability run.

- 3.2.1 changes only the icon resource, the tray activation event, the single-instance test hooks and the installer script; the capture/encode/touch/display/update-chain paths are unchanged.
- Previous records stand: Stage 11 completed one full 40-minute run on 3.0.1 (2403.8 s, 80 samples); Stage 13 ran 1260 s / 2400 s (21 minutes) before it was stopped early at the user's request (43 samples alive, 4 interactions OK, RSS 27.15 MB).
- This item is recorded honestly as **not rerun**, not as PASS.
