# Local control API — example exchanges

Companion to [the control API reference](control-api.md); it covers framing,
permissions, limits and timeouts. Every exchange below was captured from the
running engine on the default profile (strips 1 `System`, 2 `Music`, 3 `Chat`;
buses A1 `Speakers`, A2 `Headphones`, B1 `Stream Mic`, B2 `Aux`). Your IDs,
labels and device names will differ — send `get_state` first and substitute.

One request per connection, newline-terminated JSON in, one newline-terminated
JSON reply out. Every successful reply carries the request `id`, `"ok": true`
and `state` holding the complete post-command `AppState`; the `get_state`
example below shows that shape. The mutating-command examples therefore give
the complete request and the exact value that changes in the reply. `…` appears
only where an array repeats similar entries after one full entry; everywhere
else the JSON is complete.

## `get_state`

Request:

```json
{"id":1,"command":{"op":"get_state"}}
```

Response (one full strip and one full bus; further array entries marked `…`):

```json
{
  "id": 1,
  "ok": true,
  "state": {
    "strips": [
      {
        "id": 1,
        "kind": "virtual",
        "label": "System",
        "hwKey": null,
        "hwLabel": null,
        "channels": null,
        "online": true,
        "hwPresent": true,
        "gainDb": 0.0,
        "mute": false,
        "solo": false,
        "denoise": false,
        "routes": {"A1": true, "A2": false, "A3": false, "A4": false, "B1": false, "B2": false, "B3": false},
        "gate": {"enabled": false, "thresholdDb": -40.0, "attackMs": 20.0, "releaseMs": 100.0, "holdMs": 50.0},
        "comp": {"enabled": false, "thresholdDb": -18.0, "ratio": 4.0, "attackMs": 20.0, "releaseMs": 100.0, "makeupDb": 0.0},
        "eq": {
          "enabled": false,
          "bands": [
            {"kind": "low_shelf", "freqHz": 100.0, "gainDb": 0.0, "q": 0.7},
            "…"
          ],
          "color": [
            {"kind": "low_shelf", "freqHz": 300.0, "gainDb": 0.0, "q": 0.7},
            "…"
          ]
        }
      },
      "…"
    ],
    "buses": [
      {
        "id": "A1",
        "label": "Speakers",
        "targetHwKey": "alsa_output.lm-test-sink",
        "targetLabel": "linuxmeeter test sink",
        "channels": null,
        "online": true,
        "targetPresent": true,
        "gainDb": 0.0,
        "mute": false,
        "limiter": {"enabled": true, "thresholdDb": -1.0, "releaseMs": 50.0},
        "eq": {
          "enabled": false,
          "bands": [
            {"kind": "low_shelf", "freqHz": 100.0, "gainDb": 0.0, "q": 0.7},
            "…"
          ],
          "color": [
            {"kind": "low_shelf", "freqHz": 300.0, "gainDb": 0.0, "q": 0.7},
            "…"
          ]
        }
      },
      "…"
    ],
    "devices": [
      {"nodeName": "alsa_output.lm-test-sink", "description": "linuxmeeter test sink", "mediaClass": "Audio/Sink", "serial": 32, "channels": 2, "id": 32}
    ],
    "profileName": "Default",
    "profiles": ["Default"],
    "takeDefaultOutput": false,
    "volumeDevice": null,
    "denoiseMissing": false
  }
}
```

The device names above are the private test daemon's stand-in sound card; on a
real system they are your own sound card and headset node names.

Reading it:

- `hwKey` is the strip's input device (the stable PipeWire `node.name`, null for
  virtual strips) and `channels` the captured channel pair; `targetHwKey` /
  `channels` on a bus are its output device and channel pair (null on B buses).
  `hwLabel` / `targetLabel` cache the device's last friendly name
  (`node.description`) so a client can display it while the device is unplugged.
- `routes` maps every bus ID to whether the strip feeds it — this is what
  `linuxmeeter ctl list` does not show.
- `online` says the channel's own stream is live: a hardware strip needs its
  device node and capture module, an A bus its mix node and target device.
  `hwPresent` / `targetPresent` isolate the device half (always true on virtual
  strips and B buses), so a client can tell an unplugged device (`online: false`,
  presence false) from a stream that failed to initialize (presence true). A
  hardware strip whose device is unplugged stays in the list with
  `online: false` and its last `hwKey`.
- Empty collections may be omitted entirely (e.g. `apps` when no app routing
  rules exist), and non-finite gains (the −∞ silence sentinel) serialize as
  `null`.

## `set_gain`

Request:

```json
{"id":2,"command":{"op":"set_gain","target":{"strip":2},"db":-6}}
```

Reply: `"id": 2`, `"ok": true` and the full post-command `state`; strip 2's
entry in `state.strips` then has `"gainDb": -6.0` (values are clamped to the
−72..+12 dB fader range).

## `adjust_gain`

Request:

```json
{"id":3,"command":{"op":"adjust_gain","target":{"strip":2},"deltaDb":1.5}}
```

The increment resolves on the engine thread against the current gain, so
concurrent clients do not lose updates. Following the `set_gain` example above
(−6 dB + 1.5 dB), the reply's strip 2 entry has `"gainDb": -4.5`. The same
works on a bus: `{"op":"adjust_gain","target":{"bus":"A1"},"deltaDb":-3}`.

## `set_mute`

Request — the array holds the targets, even for a single channel:

```json
{"id":4,"command":{"op":"set_mute","targets":[{"bus":"A1"}],"mute":true}}
```

Reply: `"ok": true`; bus A1's entry in `state.buses` then has `"mute": true`.
One request sets every referenced channel — strip 2 and bus A1 together:

```json
{"id":10,"command":{"op":"set_mute","targets":[{"strip":2},{"bus":"A1"}],"mute":true}}
```

Reply: `"ok": true`; strip 2's entry in `state.strips` and bus A1's entry in
`state.buses` both have `"mute": true`.

## `toggle_mute`

The list resolves as one group on the engine thread: if any referenced channel
is unmuted, all of them are muted; they are unmuted only when all of them were
already muted. A single-channel list is a plain toggle:

```json
{"id":5,"command":{"op":"toggle_mute","targets":[{"bus":"A1"}]}}
```

Reply: `"ok": true`; following `set_mute` above (A1 muted), bus A1's entry has
`"mute": false`.

With several channels the group rule applies. Starting from a mixed state —
strip 2 muted, bus A1 unmuted (reachable with `set_mute` on just one of them) —
this request mutes both, because one of them is unmuted:

```json
{"id":12,"command":{"op":"toggle_mute","targets":[{"strip":2},{"bus":"A1"}]}}
```

Reply: `"ok": true`; both entries then have `"mute": true`. The same request
again unmutes both, because all of them were muted:

```json
{"id":13,"command":{"op":"toggle_mute","targets":[{"strip":2},{"bus":"A1"}]}}
```

A channel listed twice is toggled only once, and an empty array is a silent
no-op (`"ok": true`, unchanged state):

```json
{"id":14,"command":{"op":"toggle_mute","targets":[{"strip":2},{"strip":2}]}}
{"id":15,"command":{"op":"toggle_mute","targets":[]}}
```

## `set_solo`

Request:

```json
{"id":6,"command":{"op":"set_solo","strip":3,"solo":true}}
```

Reply: `"ok": true`; strip 3's entry in `state.strips` then has `"solo": true`.
Solo is its own flag — other strips keep their stored `mute` values.

## `toggle_solo`

Request:

```json
{"id":7,"command":{"op":"toggle_solo","strip":3}}
```

Following `set_solo` above (true → false), the reply's strip 3 entry has
`"solo": false`.

## `set_route`

Request:

```json
{"id":8,"command":{"op":"set_route","strip":2,"bus":"B1","on":true}}
```

Reply: `"ok": true`; strip 2's complete `routes` object in `state.strips` then
reads:

```json
{"A1":true,"A2":false,"A3":false,"A4":false,"B1":true,"B2":false,"B3":false}
```

## `toggle_route`

Request:

```json
{"id":9,"command":{"op":"toggle_route","strip":2,"bus":"B1"}}
```

Following `set_route` above (B1 true → false), strip 2's `routes` object in the
reply reads:

```json
{"A1":true,"A2":false,"A3":false,"A4":false,"B1":false,"B2":false,"B3":false}
```

## Error replies

Errors that were resolved on the engine thread (unknown IDs, invalid values)
preserve the request `id`; frames rejected while parsing use `id: 0`.

Unknown strip — the request was valid JSON and parsed, so the id survives:

```json
{"id":17,"command":{"op":"toggle_mute","targets":[{"strip":999}]}}
```

```json
{"id":17,"ok":false,"error":"unknown strip 999"}
```

Unknown bus — `B3` is a valid bus ID spelling but not part of this profile:

```json
{"id":18,"command":{"op":"set_route","strip":2,"bus":"B3","on":true}}
```

```json
{"id":18,"ok":false,"error":"unknown bus B3"}
```

Ambiguous target (both `strip` and `bus` in one array element) — rejected while
parsing, so `id` is 0:

```json
{"id":19,"command":{"op":"set_mute","targets":[{"strip":2,"bus":"A1"}],"mute":true}}
```

```json
{"id":0,"ok":false,"error":"invalid control request: data did not match any variant of untagged enum Target at line 1 column 95"}
```

The old single-target shape is rejected the same way — `target` is now an
unknown field, so existing clients fail loudly instead of being misread:

```json
{"id":22,"command":{"op":"set_mute","target":{"bus":"A1"},"mute":true}}
→ {"id":0,"ok":false,"error":"invalid control request: unknown field `target`, expected `targets` or `mute` at line 1 column 71"}
```

Unknown field, wrong value type, and malformed JSON behave the same way:

```json
{"id":20,"command":{"op":"get_state","extra":true}}
→ {"id":0,"ok":false,"error":"invalid control request: unknown field `extra`, there are no fields at line 1 column 57"}

{"id":21,"command":{"op":"set_gain","target":{"strip":2},"db":"loud"}}
→ {"id":0,"ok":false,"error":"invalid control request: invalid type: string \"loud\", expected f32 at line 1 column 79"}

not json
→ {"id":0,"ok":false,"error":"invalid control request: expected ident at line 1 column 2"}
```

An error reply never includes `state`; the mixer state is unchanged. See the
reference for the indeterminate-outcome rule on timeouts (do not blindly retry
increments or toggles).

## Trying these out

`scripts/control-client.py` sends one command and prints the reply's `state`;
it takes just the command object and chooses the request `id` itself:

```sh
python3 scripts/control-client.py '{"op":"get_state"}'
python3 scripts/control-client.py '{"op":"set_gain","target":{"strip":2},"db":-6}'
python3 scripts/control-client.py '{"op":"toggle_mute","targets":[{"bus":"A1"}]}'
```
