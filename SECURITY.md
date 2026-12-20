# Security policy

## Reporting a problem

Please report security problems privately, not as a public issue: use
**Report a vulnerability** on this repository's Security tab.

## Scope

T-50 Control talks to ZELOTES T-50 mice over USB HID and stores its settings,
backups and log in `%LOCALAPPDATA%\T50Control` (or `data\` next to a portable
exe). It makes no network connections. Relevant problems include anything that
lets a crafted settings or backup file, or a misbehaving device, make T-50
Control send unintended commands to a mouse, write outside its allowed memory
ranges, crash, or write outside its settings folder.

Only the latest release gets fixes.
