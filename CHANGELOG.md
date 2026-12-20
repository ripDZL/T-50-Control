# Changelog

Notable changes to T-50 Control. Versions follow [Semantic Versioning](https://semver.org/).

## [0.7.0] - 2026-12-20

First public release.

- **DPI & polling:** six DPI stages (200–12,800 DPI) with on/off and indicator colours, polling rate, fire interval, and Windows pointer speed and precision on the same page.
- **Buttons:** remap all nine buttons in both button groups (switched by the mode button under the mouse), including eleven media keys, with a drawing of the mouse that numbers each button. The page follows the group the mouse is using and warns if a group's mode button no longer switches groups. Keyboard keys and macros made in the official software are shown read-only.
- **Lighting:** the official driver's 13 effects with speed, brightness, direction, symmetry, cycle colours and effect colours.
- **Live effects:** Rainbow, Breathing, Colour cycle, Strobe, CPU load and Chase (experimental), plus a Live lab for the firmware's lighting modes. Never saved to the mouse.
- **Safe writes:** only the known settings areas are written, only the blocks that changed, after a backup, and every block is read back. Restore any backup from the Backups page.
- **Command line:** `t50-cli` for listing, dumping (including the whole memory with `dump --all`), decoding, scripting changes and restoring backups.
- **Portable:** single exe with a static C runtime; a `portable` file keeps everything in `data\` next to it.
- **About:** Settings shows the version with links to the releases page (to update), the repository, the website and the issue tracker. The app itself makes no network connections.
- New logo and app icon.

Earlier versions were private test builds.

[0.7.0]: https://github.com/ripDZL/T-50-Control/releases/tag/v0.7.0
