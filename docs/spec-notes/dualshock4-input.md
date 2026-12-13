# DualShock 4 input reports (read over HID on Windows)

Clean-room scope: the controller's public HID reports and Windows' public HID API, nothing
of the game. Used by `engine/nvforever/src/sony_pad.rs` and `sony_pad/windows.rs`.

## Which pads

- [documented: bundled `engine/vendor/gilrs/SDL_GameControllerDB/gamecontrollerdb.txt`,
  GUIDs `030000004c050000c405…`, `…cc09…`, `…a00b…`] Sony's vendor id is `054C`; the
  DualShock 4 is product `05C4` (first model), `09CC` (second model) and `0BA0` (Sony's
  USB wireless adapter, "Sony DualShock 4 Adapter").
- [documented: USB HID Usage Tables 1.5, Generic Desktop page] The pad's top-level
  collection is usage page `0x01` (Generic Desktop), usage `0x05` (Game Pad).

## The input report

[documented: PlayStation Developer Wiki, "DS4-USB", Data Format; "DS4-BT", input reports
0x01 and 0x11. The Bluetooth page counts a leading HID transaction byte that Windows' read
does not return, so its offsets are one more than below.]

Bytes from the start of what a read returns (the report id first):

| Report | Where the controls start (`b`) | When |
|---|---|---|
| `0x01`, USB | byte 1 | always over USB |
| `0x01`, Bluetooth (short) | byte 1 | until the pad is asked for feature report `0x02` |
| `0x11`, Bluetooth | byte 3 | after that request ("very similar to the reports sent over USB if you ignore the first 3 bytes"); Steam and DS4Windows make it |

From `b`:

| Offset | Meaning |
|---|---|
| +0, +1 | left stick X, Y (0 = left / up, 255 = right / down) |
| +2, +3 | right stick X, Y (the same) |
| +4 | low nibble: D-pad, 0 up, 1 up-right … clockwise to 7 up-left, 8 released; high nibble: square (bit 4), cross (5), circle (6), triangle (7) |
| +5 | L1 (bit 0), R1 (1), L2 pressed (2), R2 pressed (3), Share (4), Options (5), L3 (6), R3 (7) |
| +6 | PS (bit 0), touch pad click (bit 1), a report counter in bits 2-7 |
| +7, +8 | L2 and R2 analog, 0 released to 255 fully pressed |

- [documented: DS4-USB] The USB report is 64 bytes. [documented: DS4-BT] The Bluetooth
  reports are longer (`0x11` is 78 bytes), so a collection whose input report length is
  over 64 bytes is the pad on Bluetooth.
- [hypothesis] The counter is the only byte of the first nine that changes with nothing
  pressed; the reader drops it before comparing reports.

## Windows' side

[documented: Microsoft Learn, "Finding and Opening a HID Collection", "Obtaining HID
Reports", `HidD_GetAttributes`, `HidD_GetPreparsedData`, `HidP_GetCaps`, `CreateFileW`]

- `HidD_GetHidGuid` and SetupAPI (`SetupDiGetClassDevsW` with `DIGCF_PRESENT |
  DIGCF_DEVICEINTERFACE`, `SetupDiEnumDeviceInterfaces`, `SetupDiGetDeviceInterfaceDetailW`)
  list every present HID collection's device path.
- A collection opened with no access rights still answers `HidD_GetAttributes` (vendor,
  product) and `HidP_GetCaps` (usage page, usage, input report length).
- Opened with `GENERIC_READ` and `FILE_SHARE_READ | FILE_SHARE_WRITE`, a blocking
  `ReadFile` of the input report length returns one input report, report id first. Other
  programs reading the pad keep their own copy of each report.
- [documented: DS4Windows wiki, "Exclusive Mode (Hide DS4 Controller config option)"] A
  program may open the pad for itself only; then the shared open fails, and the reader
  says so in the log once.

## Why not Windows.Gaming.Input

- [observed: the owner's game logs, 2026-12-04 10:54Z and 23:44Z, with DS4Windows closed]
  Through gilrs's Windows.Gaming.Input backend a DualShock 4 gave only D-pad buttons with
  the sticks at 0.00, then no events at all.
- [hypothesis] Windows.Gaming.Input reads the pad as a generic HID device through its
  report descriptor, which describes report `0x01`; once Steam or DS4Windows has switched
  the pad to `0x11`, the `0x01` data it holds stops changing.
