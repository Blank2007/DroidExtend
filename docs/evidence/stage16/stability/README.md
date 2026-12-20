# Stage 16 Stability — Not Re-run

Stage 16 (3.2.2) did not re-run the 40-minute GUI stability test.

- At the user's request (m73376: shorten testing; m75513/m75548: status checks), the test schedule was shortened and the 40-minute stability run was not repeated for this patch release.
- The 3.2.2 changes are confined to virtual-display node enable/disable fallback, OEM-code-page decoding of pnputil output, and error-message aggregation in `dx-display`/`dx-app`; the GUI host and streaming paths are unchanged from 3.2.1.
- The last recorded stability run is Stage 13: 1260 s / 2400 s, stopped early at the user's request (43 samples, alive, 4 interactions OK, RSS 27.15 MB) — this is an early-ended run, **not** a PASS.
- Stage 11 passed one full 40-minute GUI stability run (2403.8 s, 80 samples); see `docs/evidence/stage11/real-device/stability/`.
- No PASS is claimed for Stage 16 stability; the honest boundary is recorded in the acceptance report (§4.6) and release notes.
