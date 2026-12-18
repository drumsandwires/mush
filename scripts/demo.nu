#!/usr/bin/env nu

def separator [] {
    print $"(ansi grey)─────────────────────────────────────────────────────(ansi reset)"
}

def heading [text: string] {
    separator
    print $"(ansi green_bold)▶ ($text)(ansi reset)"
    separator
}

def info [text: string] {
    print $"(ansi cyan)  ($text)(ansi reset)"
}

def code [text: string] {
    print $"(ansi grey)  $ (ansi reset)(ansi white)($text)(ansi reset)"
}

def ask [prompt: string, default: string] {
    let raw = (input $"(ansi yellow)  ($prompt) [($default)]: (ansi reset)")
    if ($raw | str trim | is-empty) { $default } else { $raw | str trim }
}

def ask_int [prompt: string] {
    let raw = (input $"(ansi yellow)  ($prompt): (ansi reset)")
    $raw | str trim | into int
}

def main [] {
    # ─── 1. List ports ────────────────────────────────────────────────────────────

    heading "1. Available MIDI ports"
    info "Listing all input and output ports visible to the conductor."
    code "midi ports"
    midi ports | table | print

    # ─── 2. Select input port ─────────────────────────────────────────────────────

    heading "2. Select input port"
    info "Enter the number of the input port you want to use."
    let in_idx   = (ask_int "Input port number")
    let in_ports = (midi ports | where direction == "input")
    let in_name  = ($in_ports | get $in_idx | get name)
    info $"Selected input: ($in_name)"
    code $"midi port in \"($in_name)\""
    midi port in $in_name

    # ─── 3. Select output port ────────────────────────────────────────────────────

    heading "3. Select output port"
    info "Enter the number of the output port you want to use."
    let out_idx   = (ask_int "Output port number")
    let out_ports = (midi ports | where direction == "output")
    let out_name  = ($out_ports | get $out_idx | get name)
    info $"Selected output: ($out_name)"
    code $"midi port out \"($out_name)\""
    midi port out $out_name

    # ─── 4. Confirm port assignment ───────────────────────────────────────────────

    heading "4. Confirm port assignment"
    info "Current port assignment:"
    code "midi port"
    midi port | table | print

    # ─── 5. Load a MIDI file ──────────────────────────────────────────────────────

    heading "5. Load a MIDI file"
    let midi_file = (ask "Path to MIDI file" "testing/fixtures/test.mid")
    info $"Loading ($midi_file)"
    code $"midi load ($midi_file)"
    midi load $midi_file
    code "midi port"
    midi port | table | print

    # ─── 6. Play ──────────────────────────────────────────────────────────────────

    heading "6. Play"
    info "Playing loaded file. Returns immediately — playback runs in the background."
    info "Stopping automatically after 3 seconds."
    code "midi play"
    midi play
    info "Playback started. Waiting 3 seconds..."
    sleep 3sec
    code "midi stop"
    midi stop
    info "Playback stopped."

    # ─── 7. Record ────────────────────────────────────────────────────────────────

    heading "7. Record"
    info "Starting recording. Play some notes on your input device."
    info "Press Enter to stop recording."
    code "midi record"
    midi record
    try {
        input "  Press Enter when you are ready to stop recording..."
    } catch {
        # Ctrl-C during input — treat as stop signal
    }
    code "midi stop"
    midi stop
    info "Recording stopped and auto-saved."

    # ─── 8. Save recording ────────────────────────────────────────────────────────

    heading "8. Save recording"
    let save_path = (ask "Save path for recording" "/tmp/demo-recording.mid")
    info $"Saving to ($save_path)"
    code $"midi save ($save_path)"
    midi save $save_path
    info "Saved:"
    ls $save_path | table | print

    # ─── 9. Monitor — symbolic output ────────────────────────────────────────────

    heading "9. Monitor — symbolic output"
    info "Streaming next 10 MIDI events in symbolic format. Play some notes."
    code "midi monitor | first 10 | table"
    midi monitor | first 10 | table | print

    # ─── 10. Monitor — pipeline: first 16 events ─────────────────────────────────

    heading "10. Monitor — pipeline: first 16 events"
    info "Collecting the first 16 MIDI events then stopping automatically."
    info "Play some notes on your input device."
    code "midi monitor | first 16 | table"
    midi monitor | first 16 | table | print

    # ─── 11. Monitor — pipeline: filter by velocity ───────────────────────────────

    heading "11. Monitor — pipeline: filter high velocity (decimal > 80)"
    info "Only events with velocity above 80 will be shown."
    info "Play some notes — hard ones will appear. First 10 matching events."
    code "midi monitor --format decimal | where vel > 80 | first 10 | table"
    midi monitor --format decimal | where vel > 80 | first 10 | table | print

    # ─── 12. Monitor — pipeline: take until stop key ─────────────────────────────

    heading "12. Monitor — pipeline: take until stop key"
    let stop_key = (ask "Stop key (note name, e.g. C4)" "C8")
    info $"Streaming events. Play notes — stream stops when you play ($stop_key) NoteOn."
    info "Events received before stop key:"
    code $"midi monitor | take until \{ |e| $e.note == \"($stop_key)\" and $e.status == \"NoteOn\" \} | table"
    midi monitor | take until { |e| $e.note == $stop_key and $e.status == "NoteOn" } | table | print
    code "midi stop"
    midi stop
    info "Stream ended."

    # ─── 13. Monitor — pipeline: unique notes ────────────────────────────────────

    heading "13. Monitor — pipeline: unique notes played"
    info "Play some notes. First 20 events collected, then unique note names shown."
    code "midi monitor | first 20 | get note | uniq | table"
    midi monitor | first 20 | get note | uniq | table | print

    # ─── 14. Monitor — pipeline: note histogram ──────────────────────────────────

    heading "14. Monitor — pipeline: note histogram"
    info "Play some notes. First 30 events collected, then histogram shown."
    code "midi monitor | first 30 | group-by note | transpose note count | each { |r| { note: $r.note, count: ($r.count | length) } } | sort-by count --reverse | table"
    midi monitor | first 30 | group-by note | transpose note count | each { |r|
        { note: $r.note, count: ($r.count | length) }
    } | sort-by count --reverse | table | print

    # ─── 15. Monitor — pipeline: log to file ─────────────────────────────────────

    heading "15. Monitor — pipeline: log to file"
    let log_path = (ask "Log file path" "/tmp/demo-session.log")
    info $"Logging first 20 events to ($log_path)"
    code $"midi monitor | first 20 | each \{ |e| $e | to nuon \} | save --force ($log_path)"
    midi monitor | first 20 | each { |e| $e | to nuon } | save --force $log_path
    info "Log saved:"
    open $log_path | table | print

    # ─── Done ─────────────────────────────────────────────────────────────────────

    separator
    print $"(ansi green_bold)  Demo complete.(ansi reset)"
    separator
}