Portable build for Windows 10 and 11 (64-bit). Nothing to install, no .NET, no background service.

## What's new

<!-- Edit before publishing. -->

## Download and run

1. Download **T50Control-{{VERSION}}-portable.zip** below and unzip it somewhere you can write to (Desktop or Documents, not Program Files).
2. Close the official ZELOTES "Gaming Mouse" software, including its tray icon.
3. Run `T50Control\t50-control.exe`. The exe isn't code-signed, so Windows SmartScreen may warn the first time: click **More info**, then **Run anyway**.

Settings, backups and the log are kept in the `data` folder next to the exe. To remove T-50 Control, delete the folder.

## Supported mice

- ZELOTES T-50 (USB ID 30FA:1440)
- ZELOTES T-50, other revision (USB ID 30FA:1E01): detected, untested

## Safety

T-50 Control never writes firmware or the memory header that holds the mouse's USB IDs. It backs up the mouse's settings before every write and reads every block back. Live effects are never saved to the mouse.

## Check the download

SHA-256 of the zip:

```
{{SHA256}}
```

In PowerShell: `Get-FileHash .\T50Control-{{VERSION}}-portable.zip`

Built from this tag by GitHub Actions on a Windows runner.
