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
