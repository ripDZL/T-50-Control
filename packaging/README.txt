T-50 Control - config app for the ZELOTES T-50 gaming mouse (USB VID 30FA)

Start:      t50-control.exe
Command line (run from this folder in a terminal):
            t50-cli dump          read the mouse, print it, save a backup
            t50-cli show          decode the current settings
            t50-cli               list all commands

Before you start: close the official "Gaming Mouse" software. Two programs
talking to the mouse at once garble each other's reads.

Data: this is a portable copy (the file "portable" sits next to the exe), so
settings, the log and backups are kept in the "data" folder here. Delete the
"portable" file to use %LOCALAPPDATA%\T50Control instead.

Safety: every save backs up the mouse's memory first, writes only the settings
it knows, and reads every block back to check it. Backups can be loaded again
on the Backups page.
