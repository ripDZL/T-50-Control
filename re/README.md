# Reverse-engineering helpers (Ghidra 11.4 headless)

Input: `app/Gaming Mouse 3.0.exe` from the official installer
(`innoextract "ZELOTES T-50 MOUSE.[20231206].exe"`). Decompiled output is not committed.

```
analyzeHeadless <proj> gm3 -import gm3.exe
analyzeHeadless <proj> gm3 -process gm3.exe -noanalysis -scriptPath re -postScript DumpHid.java out/hid.c 2
analyzeHeadless <proj> gm3 -process gm3.exe -noanalysis -scriptPath re -postScript Fix.java out/apply.c 0042ddc0 0042a7f0
analyzeHeadless <proj> gm3 -process gm3.exe -noanalysis -scriptPath re -postScript StrRefs.java out/ini.c USB_SPEED "DPI_SET*"
analyzeHeadless <proj> gm3 -process gm3.exe -noanalysis -scriptPath re -postScript AddrRefs.java out/x.c 0064e06c
```
- `DumpHid`: functions calling HID/SetupDi APIs + callers to depth N.
- `Fix`: commits callee parameter signatures, then decompiles the given functions (fixes arg-less calls).
- `StrRefs` / `AddrRefs`: functions referencing given strings / addresses.
