/// Initializes the locale using unsafe code to set the LC_NUMERIC environment variable to "C".
#[allow(unsafe_code)]
pub fn init_locale() {
    // SAFETY: This function is called once at startup on the main thread before spawning threads or
    // initializing GTK.
    unsafe {
        if let Ok(env) = std::env::var("LC_ALL")
            && !env.is_empty()
        {
            std::env::set_var("LANG", &env);
            std::env::remove_var("LC_ALL");
        }
        std::env::set_var("LC_NUMERIC", "C");
    }
}
