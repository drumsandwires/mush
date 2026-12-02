# scripts/generate-matrix.nu
# Parses nextest JSON output and splices the updated coverage matrix
# into the COVERAGE-MATRIX sentinel block in TEST.md.

def cell [results: list, pattern: string] {
    let matches = ($results | where name =~ $pattern)
    if ($matches | is-empty) { return "⬜" }
    let failed = ($matches | where status == "failed")
    if ($failed | is-empty) { "✅" } else { "❌" }
}

def main [] {
    let results = (
        open --raw target/nextest-results.json
        | lines
        | each { |line| $line | from json }
        | where type == "test"
        | where event in ["ok", "failed"]
        | select name event
        | rename name status
    )

    # pre-compute all cells
    let mi_version    = (cell $results 'test_mi_version')
    let ma_version    = (cell $results 'test_ma_version')
    let mu_version    = (cell $results 'test_mu_version')
    let nm_version    = (cell $results 'test_nu_midi_version')
    let na_version    = (cell $results 'test_nu_audio_version')

    let mi_ports      = (cell $results 'test_mi_ports')
    let mu_ports      = (cell $results 'test_mu_ports')
    let nm_ports      = (cell $results 'test_nu_midi_ports')

    let mi_port_get   = (cell $results 'test_mi_port_get')
    let mu_port_get   = (cell $results 'test_mu_port_get')
    let nm_port_get   = (cell $results 'test_nu_midi_port_get')

    let mi_port_set   = (cell $results 'test_mi_port_set')
    let mu_port_set   = (cell $results 'test_mu_port_set')
    let nm_port_set   = (cell $results 'test_nu_midi_port_set')

    let mi_load_mid   = (cell $results 'test_mi_load_mid')
    let mu_load_mid   = (cell $results 'test_mu_load_mid')
    let nm_load_mid   = (cell $results 'test_nu_midi_load_mid')

    let mi_load_mudl  = (cell $results 'test_mi_load_mudl')
    let mu_load_mudl  = (cell $results 'test_mu_load_mudl')
    let nm_load_mudl  = (cell $results 'test_nu_midi_load_mudl')

    let mi_play       = (cell $results 'test_mi_play')
    let mu_play       = (cell $results 'test_mu_play')
    let nm_play       = (cell $results 'test_nu_midi_play')

    let mi_stop       = (cell $results 'test_mi_stop')
    let mu_stop       = (cell $results 'test_mu_stop')
    let nm_stop       = (cell $results 'test_nu_midi_stop')

    let nm_pipe_play  = (cell $results 'test_nu_pipeline_open_midi_play')
    let nm_pipe_filt  = (cell $results 'test_nu_pipeline_list_midi_play')

    let mi_send       = (cell $results 'test_mi_send')
    let mu_send       = (cell $results 'test_mu_send')
    let nm_send       = (cell $results 'test_nu_midi_send')

    let mi_save_mudl  = (cell $results 'test_mi_save_mudl')
    let mu_save_mudl  = (cell $results 'test_mu_save_mudl')
    let nm_save_mudl  = (cell $results 'test_nu_midi_save_mudl')

    let mi_save_mid   = (cell $results 'test_mi_save_mid')
    let mu_save_mid   = (cell $results 'test_mu_save_mid')
    let nm_save_mid   = (cell $results 'test_nu_midi_save_mid')

    let ma_hosts      = (cell $results 'test_ma_hosts')
    let mu_hosts      = (cell $results 'test_mu_hosts')
    let na_hosts      = (cell $results 'test_nu_audio_hosts')

    let ma_host_get   = (cell $results 'test_ma_host_get')
    let mu_host_get   = (cell $results 'test_mu_host_get')
    let na_host_get   = (cell $results 'test_nu_audio_host_get')

    let ma_host_set   = (cell $results 'test_ma_host_set')
    let mu_host_set   = (cell $results 'test_mu_host_set')
    let na_host_set   = (cell $results 'test_nu_audio_host_set')

    let ma_devices    = (cell $results 'test_ma_devices')
    let mu_devices    = (cell $results 'test_mu_devices')
    let na_devices    = (cell $results 'test_nu_audio_devices')

    let ma_device_get = (cell $results 'test_ma_device_get')
    let mu_device_get = (cell $results 'test_mu_device_get')
    let na_device_get = (cell $results 'test_nu_audio_device_get')

    let matrix = [
        "| Command | Tier | mish | mash | mush | nu_midi | nu_audio | Blocker |"
        "|---------|------|------|------|------|---------|----------|---------|"
        $"| `version` | I+P | ($mi_version) | ($ma_version) | ($mu_version) | ($nm_version) | ($na_version) | |"
        $"| `ports` | I+P | ($mi_ports) | N/A | ($mu_ports) | ($nm_ports) | N/A | |"
        $"| `port` get | I+P | ($mi_port_get) | N/A | ($mu_port_get) | ($nm_port_get) | N/A | |"
        $"| `port` set | I+P | ($mi_port_set) | N/A | ($mu_port_set) | ($nm_port_set) | N/A | ~~#79~~ ~~#80~~ |"
        $"| `load` .mid | I+P | ($mi_load_mid) | N/A | ($mu_load_mid) | ($nm_load_mid) | N/A | ~~#90~~ |"
        $"| `load` .mudl | I+P | ($mi_load_mudl) | N/A | ($mu_load_mudl) | ($nm_load_mudl) | N/A | ~~#90~~ |"
        $"| `play` | I+S | ($mi_play) | N/A | ($mu_play) | ($nm_play) | N/A | ~~#82~~ ~~#83~~ |"
        $"| `stop` | I+P | ($mi_stop) | N/A | ($mu_stop) | ($nm_stop) | N/A | |"
        $"| `pipeline play` | P | N/A | N/A | N/A | ($nm_pipe_play) | N/A | |"
        $"| `pipeline play` filtered | P | N/A | N/A | N/A | ($nm_pipe_filt) | N/A | |"
        $"| `send` | U+I+P | ($mi_send) | N/A | ($mu_send) | ($nm_send) | N/A | |"
        "| `monitor` | S | 🚧 | N/A | 🚧 | 🚧 | N/A | #116 #117 |"
        "| `record` | S | 💨 | N/A | 💨 | 💨 | N/A | |"
        $"| `save` .mudl | I+P | ($mi_save_mudl) | N/A | ($mu_save_mudl) | ($nm_save_mudl) | N/A | |"
        $"| `save` .mid | I+P | ($mi_save_mid) | N/A | ($mu_save_mid) | ($nm_save_mid) | N/A | |"
        $"| `audio hosts` | I+P | N/A | ($ma_hosts) | ($mu_hosts) | N/A | ($na_hosts) | |"
        $"| `audio host` get | I+P | N/A | ($ma_host_get) | ($mu_host_get) | N/A | ($na_host_get) | |"
        $"| `audio host` set | I+P | N/A | ($ma_host_set) | ($mu_host_set) | N/A | ($na_host_set) | |"
        $"| `audio devices` | I+P | N/A | ($ma_devices) | ($mu_devices) | N/A | ($na_devices) | |"
        $"| `audio device` get | I+P | N/A | ($ma_device_get) | ($mu_device_get) | N/A | ($na_device_get) | |"
        "| `audio device` set | I+P | N/A | 🔮 | 🔮 | N/A | 🔮 | |"
    ]

    let table = ($matrix | str join "\n")

    let doc = (open --raw docs/TEST.md)
    let before = ($doc | split row "<!-- COVERAGE-MATRIX:BEGIN -->" | first)
    let after  = ($doc | split row "<!-- COVERAGE-MATRIX:END -->"   | last)

    let updated = $"($before)<!-- COVERAGE-MATRIX:BEGIN -->\n($table)\n<!-- COVERAGE-MATRIX:END -->($after)"
    $updated | save -f docs/TEST.md

    print "Coverage matrix updated in docs/TEST.md"
}
