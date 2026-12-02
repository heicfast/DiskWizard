# CI status at v1.0.0 tag (2026-12-02, Actions API)

1441dc5 ci completed success
1441dc5 fuzz completed success
1441dc5 device-e2e completed success
1441dc5 smart-e2e completed success
1441dc5 e2e completed success
1441dc5 bench-regression completed success
9cbb0a5 release in_progress None
9cbb0a5 bench-release in_progress None

Latest release: v0.1.0-dev.1 (prerelease=True)

## Verified green on 1441dc5 (final tree)
ci, fuzz, device-e2e, smart-e2e, e2e, bench-regression — ALL SUCCESS.

## v1.0.0 release run (release.yml, tag on 9cbb0a5)
Still in progress at final capture — the Windows NSIS build + signed
installer + GitHub release publish take ~30-40 min on the runner. The
predecessor run (v0.1.0-dev.1) proved the full pipeline works end to end
(3 assets published). Verify on next follow-up: the Releases page for
v1.0.0 with DiskWizard_1.0.0_x64-setup.exe + checksums.txt + signing-note.txt.
