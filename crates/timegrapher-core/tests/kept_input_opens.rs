//! The app opens the microphone it kept, never one whose name only holds
//! that one's (#4099), and a name two inputs share opens neither
//! (#4175). One test, because it sets `ALSA_CONFIG_PATH` for
//! the whole process: ALSA then has this test's inputs alone. Listing the
//! inputs opens none (#4530), in a process of its own.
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

    // Opened again, it sends where it sent before (#4530).
    std::fs::write(&conf, input("micb")).unwrap();
    let c = capture::open_input(Some("alsa:micb"), None).unwrap();
    let heard = || {
        let wait = std::time::Duration::from_secs(5);
        matches!(c.rx.recv_timeout(wait), Ok(capture::Event::Audio(_)))
    };
    assert!(heard());
    c.stream.as_ref().unwrap().open_again().unwrap();
    while c.rx.try_recv().is_ok() {}
    assert!(heard());
    let _ = std::fs::remove_file(&conf);
}

/// Listing the inputs opens none, and finding one opens no other: another
/// station may be recording from it (#4530). ALSA names on stderr each of
/// these it is asked to open, as their sound is missing, so this test runs
/// itself in a process of its own to read it.
#[test]
fn listing_the_inputs_opens_none() {
    const CHILD: &str = "OTG_TEST_LISTS";
    if std::env::var_os(CHILD).is_some() {
        assert_eq!(capture::list().unwrap().len(), 2);
        eprintln!("NEXT");
        capture::find(Some("micb")).unwrap();
        eprintln!("NEXT");
        assert_eq!(capture::list_formats().unwrap().len(), 2);
        return;
    }
    let conf = std::env::temp_dir().join(format!("tg-listed-input-{}.conf", std::process::id()));
    let input = |name: &str| {
        format!(
            "pcm.{name} {{ type file slave.pcm {{ type null }} file /dev/null \
             infile \"/missing/{name}\"\n hint {{ show on\n description \"{name}\" }} }}\n"
        )
    };
    std::fs::write(&conf, input("mica") + &input("micb")).unwrap();
    let ran = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "listing_the_inputs_opens_none", "--nocapture"])
        .env(CHILD, "1")
        .env("ALSA_CONFIG_PATH", &conf)
        .output()
        .unwrap();
    let _ = std::fs::remove_file(&conf);
    let said = String::from_utf8_lossy(&ran.stderr).into_owned();
    assert!(ran.status.success(), "{said}");
    let opened: Vec<[bool; 2]> = said
        .split("NEXT")
        .map(|s| ["mica", "micb"].map(|m| s.contains(&format!("/missing/{m}"))))
        .collect();
    let (listed, found, asked) = ([false, false], [false, true], [true, true]);
    assert_eq!(opened, [listed, found, asked], "{said}");
}
