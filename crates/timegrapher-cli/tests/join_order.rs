//! The command line says, as the app does, when the files it reads as one
//! recording were written in another order than they are joined in (#1203).

use std::process::Command;

#[test]
fn files_joined_out_of_their_written_order_are_noted() {
    let dir = std::env::temp_dir().join(format!("tg-cli-join-order-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // 30 s each: a take of 1 s entries panics in `session` (#1207).
    let a = timegrapher_core::audio::Audio {
        samples: vec![0.0; 8000 * 30],
        sample_rate: 8000,
    };
    for name in ["a.wav", "b.wav"] {
        timegrapher_core::audio::write_wav(&dir.join(name), &a).unwrap();
    }
    std::fs::File::options()
        .write(true)
        .open(dir.join("b.wav"))
        .unwrap()
        .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(3600))
        .unwrap();
    let stderr = |command: &str, files: &[&str]| {
        let run = Command::new(env!("CARGO_BIN_EXE_timegrapher"))
            .current_dir(&dir)
            .arg(command)
            .args(files.iter().map(|f| dir.join(f)))
            .output()
            .unwrap();
        String::from_utf8_lossy(&run.stderr).into_owned()
    };
    let note = "note: b.wav was written before a.wav, which comes ahead of it: check the \
                order the files are joined in.";
    assert!(stderr("long", &["a.wav", "b.wav"]).contains(note));
    assert!(!stderr("long", &["b.wav", "a.wav"]).contains("check the order"));
    // The folder as a take, its session file listing a before b: `series`
    // reads it through its session file, `session` reads each entry.
    std::fs::write(
        dir.join("session.toml"),
        "[[recording]]\nfile = \"a.wav\"\nposition = \"DU\"\n\n\
         [[recording]]\nfile = \"b.wav\"\nposition = \"DU\"\n",
    )
    .unwrap();
    for command in ["series", "session"] {
        let said = stderr(command, &["."]);
        assert!(said.contains(note), "{command}: {said}");
    }
    // Two others named are read with nothing said of the files beside them
    // (#3881).
    std::fs::remove_file(dir.join("session.toml")).unwrap();
    for name in ["DU.wav", "DD.wav"] {
        timegrapher_core::audio::write_wav(&dir.join(name), &a).unwrap();
    }
    let said = stderr("session", &["DU.wav", "DD.wav"]);
    assert!(
        said.contains("DU.wav") && !said.contains("written before"),
        "{said}"
    );
    // A file gone back to for another position is read once in the order.
    std::fs::write(
        dir.join("session.toml"),
        "[[recording]]\nfile = \"b.wav\"\nposition = \"DU\"\nend_s = 15.0\n\n\
         [[recording]]\nfile = \"a.wav\"\nposition = \"CD\"\n\n\
         [[recording]]\nfile = \"b.wav\"\nposition = \"DD\"\nstart_s = 15.0\n",
    )
    .unwrap();
    let said = stderr("session", &["session.toml"]);
    assert!(!said.contains("written before"), "{said}");
    std::fs::remove_dir_all(&dir).ok();
}
