#[path = "../src/translate/host_wave.rs"]
mod host_wave;

use victory_shader::emit::{host_settings, set_host_max_wave};

#[test]
fn asked_width_survives_first_host_probe() {
    let wave = host_wave::select(Some("32"));
    std::thread::scope(|scope| {
        host_wave::spawn(scope, wave, || {
            // Windows publishes WaveLaneCountMax before the cache fingerprints
            // host_settings() and the translator reads the same effective width.
            set_host_max_wave(64);
            assert_eq!(host_settings()[0], 32);
        });
    });
    // A thread outside translate still sees the adapter.
    assert_eq!(host_settings()[0], 64);

    // This integration binary owns the mock adapter state. Exercise the
    // shared worker setup with no probe (ordinary) and a later probe (warm).
    for (wave, ordinary, warm) in [
        (None, 0, 64),
        (Some("32"), 32, 32),
        (Some("bad"), 0, 64),
        (Some("0"), 0, 0),
        (Some(" 32"), 0, 64),
    ] {
        set_host_max_wave(0);
        std::thread::scope(|scope| {
            host_wave::spawn(scope, host_wave::select(wave), || {
                assert_eq!(host_settings()[0], ordinary, "{wave:?}");
                set_host_max_wave(64);
                assert_eq!(host_settings()[0], warm, "{wave:?}");
            });
        });
    }
    set_host_max_wave(0);
}
