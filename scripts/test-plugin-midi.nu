# Test script for nu_plugin_midi
# Run with: nu scripts/test-plugin.nu

# ── Setup ─────────────────────────────────────────────────────────────────────

# plugin add ./target/debug/nu_plugin_midi
# plugin use midi

print "=== midi ports ==="
midi ports

print ""
print "=== midi port (before set) ==="
midi port

print ""
print "=== midi port out (set) ==="
# Replace with a substring of an actual port name from `midi ports` output
midi port out "FLUID Synth (424545):Synth input port (424545:0) 128:0"
print ""
print "=== midi port (after set) ==="
midi port

print ""
print "=== midi port in (set) ==="
midi port in "OnScreen Piano:OnScreen Piano 129:0"


print ""
print "=== midi port (after both set) ==="
midi port

print ""
print "=== midi ports (piped into table) ==="
midi ports | table

print ""
print "=== midi ports (filtered to input only) ==="
midi ports | where direction == "input"

print ""
print "=== midi monitor (Ctrl-C to stop) ==="
midi monitor | each { |event|
    print $"ch:($event.channel) note:($event.note) vel:($event.vel)"
}

# ==============================================================================

# Basic receive — wait up to 2 seconds for any MIDI input
midi receive --timeout 2sec

# Capture exactly 4 messages then stop
midi receive --count 4

# Capture with idle timeout — stops 500ms after last message
midi receive --count 16 --timeout 500ms

# Pipeline into Nu table operations
midi receive --count 8 | where type == "NoteOn"
midi receive --count 8 | select type channel note
midi receive --count 8 | group-by type

# SysEx identity request → capture response
# F0 7E 7F 06 01 F7 = Universal Device Identity Request
midi send F0 7E 7F 06 01 F7 --receive | midi receive --timeout 2sec

# Capture and save to file for later inspection
midi receive --count 32 | to json | save midi-dump.json

# Watch for a specific note
midi receive --count 64 | where { |r| $r.type == "NoteOn" and $r.channel == 0 }

# Count events by type
midi receive --timeout 5sec | group-by type | transpose key count | sort-by count -r

# ==============================================================================

# Smoke test — receive returns a table with expected columns
let result = midi receive --timeout 500ms
$result | columns | assert equal ["type", "channel", "data", "decoded", "timestamp"]

# NoteOn channel field is an int, not null
let notes = midi receive --count 1 --timeout 2sec
if ($notes | length) > 0 {
    let row = $notes | first
    assert ($row.type == "NoteOn" or $row.type == "NoteOff")
    assert ($row.channel | describe) == "int"
    assert ($row.data | describe) == "list<int>"
}
