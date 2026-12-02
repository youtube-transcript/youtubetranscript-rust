//! Environment handling lives in its own test binary: it mutates process
//! environment variables, so it must not share a process with other tests.

use youtubetranscript_net::Client;

#[test]
fn environment_configuration() {
    std::env::remove_var("YTT_API_KEY");
    std::env::remove_var("YTT_BASE_URL");

    // No key anywhere: construction fails, nothing is sent.
    let err = Client::new().err().expect("must fail without a key");
    assert_eq!((err.status, err.code.as_str()), (0, "API_KEY_REQUIRED"));

    // Empty variable counts as missing.
    std::env::set_var("YTT_API_KEY", "");
    assert_eq!(Client::new().err().unwrap().code, "API_KEY_REQUIRED");
    assert_eq!(
        Client::builder().build().err().unwrap().code,
        "API_KEY_REQUIRED"
    );

    // Key from the environment works; the explicit key wins.
    std::env::set_var("YTT_API_KEY", "ytt_from_env");
    assert!(Client::new().is_ok());
    assert!(Client::builder().api_key("explicit").build().is_ok());
}
