/// The width `VICTORY_HOST_WAVE` asks for, read once, before dispatching
/// either translate mode.
pub(crate) fn select(wave: Option<&str>) -> Option<u32> {
    wave.and_then(|value| value.parse::<u32>().ok())
}

/// Both translate modes start their workers here. Set the explicit width
/// before the worker can open the host, fingerprint a shader, or translate.
pub(crate) fn spawn<'scope>(
    scope: &'scope std::thread::Scope<'scope, '_>,
    wave: Option<u32>,
    work: impl FnOnce() + Send + 'scope,
) {
    scope.spawn(move || {
        victory_shader::emit::set_thread_max_wave(wave);
        work();
    });
}
