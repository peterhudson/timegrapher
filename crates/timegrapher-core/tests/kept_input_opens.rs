//! The app opens the microphone it kept, never one whose name only holds
//! that one's (#4099), and a name two inputs share opens neither
//! (#4175). One test, because it sets `ALSA_CONFIG_PATH` for
//! the whole process: ALSA then has this test's inputs alone.
#![cfg(target_os = "linux")]

use timegrapher_core::capture;

#[test]
fn an_unplugged_input_does_not_open_another_whose_name_starts_with_its() {
    let input = |name: &str| {
        format!("pcm.{name} {{ type null\n hint {{ show on\n description \"{name}\" }} }}\n")
    };
    let conf = std::env::temp_dir().join(format!("tg-kept-input-{}.conf", std::process::id()));
    std::env::set_var("ALSA_CONFIG_PATH", &conf);
    // `bench1` is unplugged.
    std::fs::write(&conf, input("bench10")).unwrap();
    let listed: Vec<String> = (capture::list().unwrap().into_iter())
        .map(|d| d.id)
        .collect();
    assert_eq!(listed, ["alsa:bench10"]);

    let opened = |id: &str| capture::open_input(Some(id), None).map(|c| c.device_id.clone());
    assert_eq!(
        opened("alsa:bench1"),
        Err(capture::no_input_error(Some("alsa:bench1")))
    );
    assert_eq!(opened("alsa:bench10"), Ok(Some("alsa:bench10".into())));
    // A name typed on the command line may still be a part of one.
    let typed = capture::find(Some("bench1")).unwrap().1;
    assert_eq!(typed.id, "alsa:bench10");

    // The whole name of two inputs is refused, as a part of it is; their
    // ids open them (#4175).
    let twin = |id: &str| input(id).replace(&format!("\"{id}\""), "\"USB PnP Sound Device\"");
    std::fs::write(&conf, twin("mica") + &twin("micb")).unwrap();
    let find = |query: &str| capture::find(Some(query)).map(|f| f.1.id);
    for query in ["USB PnP Sound Device", "PnP"] {
        assert_eq!(
            find(query).unwrap_err(),
            format!("'{query}' matches several inputs: alsa:mica, alsa:micb; give the whole id")
        );
    }
    assert_eq!(find("micb").as_deref(), Ok("alsa:micb"));
    std::fs::write(&conf, twin("mica")).unwrap();
    assert_eq!(find("usb pnp sound device").as_deref(), Ok("alsa:mica"));
    let _ = std::fs::remove_file(&conf);
}
