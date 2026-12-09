# TODO

## Support TP-Link Kasa lights

Control Kasa smart lights locally, the same way as the Tuya plugs, so the Kasa
app isn't needed anymore.

- Kasa devices use TP-Link's own local protocol, not Tuya's. They'll need their
  own module next to `tuya.rs`, plus a "brand" field on each device.
- Newer Kasa firmware uses an encrypted protocol (KLAP) that needs the TP-Link
  account email and password; older firmware uses a simpler one that needs no
  login. Check which one these lights use before choosing an approach.
- Discovery: Kasa devices answer a UDP broadcast on port 9999 (older) or
  20002 (newer), so the network scan can find them.
- Lights may also support brightness and color, which the UI doesn't have yet.
